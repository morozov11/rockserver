//! Pre-persistence admission checks for command submissions.

use time::OffsetDateTime;
use uuid::Uuid;

use crate::{
    device_control::{
        CommandBody, CommandReservation, DeviceCommand, DeviceControlStore, DeviceId, DeviceRole,
        StreamSource, Timestamp,
    },
    device_control_presence::{ActiveDevice, ConnectionRegistry},
};

use super::support::{fingerprint, required_scope, timestamp, validation_error};
use super::{CommandError, DEFAULT_TIMEOUT, MAX_TIMEOUT};

/// Validates the controller connection and grants, returning the current controller state.
pub(super) fn controller_connection(
    registry: &ConnectionRegistry,
    owner_id: Uuid,
    controller_device_id: Uuid,
    controller_connection_id: Uuid,
) -> Result<ActiveDevice, CommandError> {
    let controller = registry
        .active_for(owner_id, controller_device_id)
        .filter(|active| active.connection_id == controller_connection_id)
        .ok_or(CommandError { code: "forbidden" })?;
    if !controller.manifest.roles.contains(&DeviceRole::Controller) {
        return Err(CommandError { code: "forbidden" });
    }
    Ok(controller)
}

/// Validates the command payload, origin gate, and controller scope before persistence.
pub(super) fn validate_submission(
    controller: &ActiveDevice,
    command: &DeviceCommand,
    received_at: &Timestamp,
) -> Result<(), CommandError> {
    command.validate_at(received_at).map_err(validation_error)?;
    command.executable().map_err(validation_error)?;
    // Only the router itself may originate the server-resolved stream variant; the frozen
    // contract rejects a controller-supplied source=rockserver_catalog as invalid_payload.
    if matches!(
        &command.body,
        CommandBody::PlayStream {
            source: StreamSource::RockserverCatalog,
            ..
        }
    ) {
        return Err(CommandError {
            code: "invalid_payload",
        });
    }
    let required_scope = required_scope(&command.body);
    if !controller.scopes.contains(&required_scope) {
        return Err(CommandError { code: "forbidden" });
    }
    Ok(())
}

/// Loads the active target connection, or classifies an offline/unknown target.
pub(super) async fn active_target(
    registry: &ConnectionRegistry,
    store: &dyn DeviceControlStore,
    owner_id: Uuid,
    target_device_id: DeviceId,
) -> Result<ActiveDevice, CommandError> {
    match registry.active_for(owner_id, target_device_id.0) {
        Some(target) => Ok(target),
        None => match store.load_manifest(owner_id, target_device_id).await {
            Ok(Some(_)) => Err(CommandError {
                code: "target_offline",
            }),
            Ok(None) => Err(CommandError { code: "forbidden" }),
            Err(_) => Err(CommandError {
                code: "persistence_unavailable",
            }),
        },
    }
}

/// Computes the validated request fingerprint and assigns the bounded server deadline.
pub(super) fn prepare_reservation(
    command: &mut DeviceCommand,
    now: OffsetDateTime,
) -> Result<(CommandReservation, OffsetDateTime), CommandError> {
    // The fingerprint represents the client-visible validated request. The server-selected
    // default deadline is intentionally excluded so a retry with the same command ID replays.
    let fingerprint = fingerprint(command).map_err(|_| CommandError {
        code: "invalid_payload",
    })?;
    let deadline = command
        .deadline_at
        .as_ref()
        .map(Timestamp::instant)
        .unwrap_or(now + time::Duration::seconds(DEFAULT_TIMEOUT.as_secs() as i64));
    if deadline <= now || deadline > now + time::Duration::seconds(MAX_TIMEOUT.as_secs() as i64) {
        return Err(CommandError {
            code: "command_timeout",
        });
    }
    command.deadline_at = Some(timestamp(deadline));
    Ok((
        CommandReservation {
            command: command.clone(),
            fingerprint,
            deadline_at: command
                .deadline_at
                .clone()
                .expect("command deadline assigned"),
        },
        deadline,
    ))
}
