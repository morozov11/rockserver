//! HTTP handler for the device-control directory endpoint.

use axum::{
    Json,
    extract::{Query, State, rejection::QueryRejection},
    http::{HeaderMap, StatusCode, header},
    response::{IntoResponse, Response},
};
use serde_json::json;
use uuid::Uuid;

use crate::{
    auth::OwnedDevice,
    device_control::{DeviceControlScope, DeviceControlStore, DeviceId, DeviceManifest},
    device_control_auth::DeviceControlAuthenticationError,
    persistence::PostgresAccountStore,
};

use super::super::{
    control_auth::authenticate_control_ingress,
    state::AppState,
    transport::{error_response, request_id, retry_after, unauthorized_response, with_request_id},
};
use super::{
    MAX_DIRECTORY_DEVICES,
    dto::{DirectoryDeviceDto, DirectoryDto, DirectoryEntityDto, DirectoryFilters},
    projection::{directory_device_dto, matches_filters, now},
};

/// Reads the bounded controller directory after native control authentication and scope checks.
pub(in crate::http) async fn get(
    State(state): State<AppState>,
    headers: HeaderMap,
    filters: Result<Query<DirectoryFilters>, axum::extract::rejection::QueryRejection>,
) -> Response {
    match directory_response(&state, &headers, filters).await {
        Ok(response) => response,
        Err(response) => *response,
    }
}

/// Authenticated directory caller with the stores checked for this request.
struct DirectoryReadContext<'a> {
    request_id: String,
    user_id: Uuid,
    scopes: Vec<DeviceControlScope>,
    account_store: &'a PostgresAccountStore,
    control_store: &'a dyn DeviceControlStore,
}

/// Builds the directory HTTP response, boxing error responses to keep the result small.
async fn directory_response(
    state: &AppState,
    headers: &HeaderMap,
    filters: Result<Query<DirectoryFilters>, QueryRejection>,
) -> Result<Response, Box<Response>> {
    let request_id = request_id(headers);
    let filters = validate_filters(filters, &request_id)?;
    let context = authenticate_directory_caller(state, headers, &request_id).await?;
    let devices =
        load_owned_devices(context.account_store, context.user_id, &context.request_id).await?;
    let cursor = state.control_state_hub.cursor(context.user_id);
    let entries = project_directory_devices(state, &context, &filters, devices).await?;
    let mut response = with_request_id(
        Json(DirectoryDto {
            protocol_version: 1,
            generated_at: now(),
            directory_revision: cursor.max(1),
            granted_scopes: context.scopes,
            devices: entries,
        })
        .into_response(),
        &context.request_id,
    );
    response.headers_mut().insert(
        header::CACHE_CONTROL,
        header::HeaderValue::from_static("no-store"),
    );
    Ok(response)
}

/// Parses and validates directory query filters before any authentication work.
fn validate_filters(
    filters: Result<Query<DirectoryFilters>, QueryRejection>,
    request_id: &str,
) -> Result<DirectoryFilters, Box<Response>> {
    let Query(filters) = filters.map_err(|_| Box::new(invalid_directory_filter(request_id)))?;
    if filters.device_class.as_ref().is_some_and(|value| {
        value.is_empty()
            || value.len() > 64
            || !value
                .bytes()
                .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == b'_')
    }) {
        return Err(Box::new(invalid_directory_filter(request_id)));
    }
    Ok(filters)
}

/// Authenticates the controller credential and verifies its granted directory read scope.
async fn authenticate_directory_caller<'a>(
    state: &'a AppState,
    headers: &HeaderMap,
    request_id: &str,
) -> Result<DirectoryReadContext<'a>, Box<Response>> {
    let Some(resolver) = state.control_session_resolver.as_ref() else {
        return Err(Box::new(control_unavailable(request_id)));
    };
    let principal = match authenticate_control_ingress(headers, resolver.as_ref()).await {
        Ok(principal) => principal,
        Err(DeviceControlAuthenticationError::InvalidCredential) => {
            return Err(Box::new(unauthorized_response(request_id)));
        }
        Err(DeviceControlAuthenticationError::Unavailable) => {
            return Err(Box::new(retry_after(
                error_response(
                    StatusCode::SERVICE_UNAVAILABLE,
                    "control_auth_unavailable",
                    "Device control authentication is temporarily unavailable.",
                    request_id,
                    json!({}),
                ),
                1,
            )));
        }
    };
    let (Some(account_store), Some(control_store)) =
        (state.account_store.as_ref(), state.control_store.as_ref())
    else {
        return Err(Box::new(control_unavailable(request_id)));
    };
    let caller_manifest = match control_store
        .load_manifest(principal.user_id, DeviceId(principal.device_id))
        .await
    {
        Ok(Some(manifest)) => manifest,
        Ok(None) => return Err(Box::new(directory_forbidden(request_id))),
        Err(_) => return Err(Box::new(control_projection_unavailable(request_id))),
    };
    let scopes = granted_scopes(&caller_manifest);
    if !scopes.contains(&DeviceControlScope::DirectoryRead) {
        return Err(Box::new(directory_forbidden(request_id)));
    }
    Ok(DirectoryReadContext {
        request_id: request_id.to_owned(),
        user_id: principal.user_id,
        scopes,
        account_store,
        control_store: &**control_store,
    })
}

/// Loads the caller's owned devices while enforcing the directory device bound.
async fn load_owned_devices(
    account_store: &PostgresAccountStore,
    user_id: Uuid,
    request_id: &str,
) -> Result<Vec<OwnedDevice>, Box<Response>> {
    match account_store.list_owned_devices(user_id).await {
        Ok(devices) if devices.len() <= MAX_DIRECTORY_DEVICES => Ok(devices),
        Ok(_) | Err(_) => Err(Box::new(control_projection_unavailable(request_id))),
    }
}

/// Projects each owned device whose manifest matches the filters into a directory entry.
async fn project_directory_devices(
    state: &AppState,
    context: &DirectoryReadContext<'_>,
    filters: &DirectoryFilters,
    devices: Vec<OwnedDevice>,
) -> Result<Vec<DirectoryDeviceDto>, Box<Response>> {
    let include_states = context
        .scopes
        .contains(&DeviceControlScope::EntityStateRead);
    let mut entries = Vec::new();
    for device in devices {
        let device_id = DeviceId(device.id);
        let Some(manifest) = context
            .control_store
            .load_manifest(context.user_id, device_id)
            .await
            .map_err(|_| Box::new(control_projection_unavailable(&context.request_id)))?
        else {
            continue;
        };
        if !matches_filters(&manifest, filters) {
            continue;
        }
        let state_snapshot = context
            .control_store
            .load_device_state(context.user_id, device_id)
            .await
            .map_err(|_| Box::new(control_projection_unavailable(&context.request_id)))?;
        let entities = project_entities(
            context.control_store,
            context.user_id,
            device_id,
            &manifest,
            include_states,
            &context.request_id,
        )
        .await?;
        let online = state
            .control_registry
            .active_for(context.user_id, device.id)
            .is_some();
        entries.push(directory_device_dto(
            device,
            manifest,
            state_snapshot,
            entities,
            online,
            include_states,
        ));
    }
    Ok(entries)
}

/// Loads per-entity state for one device when the caller holds the state-read scope.
async fn project_entities(
    control_store: &dyn DeviceControlStore,
    user_id: Uuid,
    device_id: DeviceId,
    manifest: &DeviceManifest,
    include_states: bool,
    request_id: &str,
) -> Result<Vec<DirectoryEntityDto>, Box<Response>> {
    let mut entities = Vec::with_capacity(manifest.entities.len());
    for entity in manifest.entities.clone() {
        let entity_id = entity.entity_id.clone();
        let entity_state = if include_states {
            match control_store
                .load_entity_state(user_id, device_id, &entity_id)
                .await
            {
                Ok(value) => value,
                Err(_) => {
                    return Err(Box::new(control_projection_unavailable(request_id)));
                }
            }
        } else {
            None
        };
        entities.push(DirectoryEntityDto {
            entity,
            state: entity_state,
        });
    }
    Ok(entities)
}

/// Server policy for the existing registered controller class; manifest roles stay separate DTO facts.
pub(crate) fn granted_scopes(manifest: &DeviceManifest) -> Vec<DeviceControlScope> {
    if manifest
        .roles
        .contains(&crate::device_control::DeviceRole::Controller)
    {
        vec![
            DeviceControlScope::DirectoryRead,
            DeviceControlScope::EntityStateRead,
            DeviceControlScope::MediaControl,
            DeviceControlScope::DisplayControl,
            DeviceControlScope::ActuatorControl,
        ]
    } else {
        Vec::new()
    }
}

/// Builds the bad-request response for malformed or unsupported directory filters.
fn invalid_directory_filter(request_id: &str) -> Response {
    error_response(
        StatusCode::BAD_REQUEST,
        "invalid_directory_filter",
        "Directory filters are invalid or unsupported.",
        request_id,
        json!({}),
    )
}

/// Builds the retryable response used when control ingress dependencies are unavailable.
fn control_unavailable(request_id: &str) -> Response {
    retry_after(
        error_response(
            StatusCode::SERVICE_UNAVAILABLE,
            "control_unavailable",
            "Device control is temporarily unavailable.",
            request_id,
            json!({}),
        ),
        1,
    )
}

/// Builds the retryable response used when durable control projections cannot be read.
fn control_projection_unavailable(request_id: &str) -> Response {
    retry_after(
        error_response(
            StatusCode::SERVICE_UNAVAILABLE,
            "control_projection_unavailable",
            "Device control projection is temporarily unavailable.",
            request_id,
            json!({}),
        ),
        1,
    )
}

/// Builds the forbidden response for callers without a directory-granting manifest.
fn directory_forbidden(request_id: &str) -> Response {
    error_response(
        StatusCode::FORBIDDEN,
        "directory_forbidden",
        "Directory access is not permitted.",
        request_id,
        json!({}),
    )
}
