//! Protocol helpers shared by command admission and lifecycle handling.

use sha2::{Digest, Sha256};
use time::{OffsetDateTime, format_description::well_known::Rfc3339};
use uuid::Uuid;

use crate::{
    device_control::{
        CommandBody, CommandId, CommandReceived, CommandResult, CommandStatus, DeviceCommand,
        DeviceControlScope, DeviceControlStore, DeviceId, DomainError, StoreOutcome, Timestamp,
        ValidationError,
    },
    device_control_presence::{ConnectionRegistry, OutboundFrame},
};

use super::CommandError;

/// Maps a command body to the scope a controller must hold to submit it.
pub(super) fn required_scope(body: &CommandBody) -> DeviceControlScope {
    match body {
        CommandBody::Display { .. } => DeviceControlScope::DisplayControl,
        CommandBody::Actuator { .. } => DeviceControlScope::ActuatorControl,
        _ => DeviceControlScope::MediaControl,
    }
}

/// Replays the receipt (and any stored result) of an already reserved command.
#[allow(clippy::too_many_arguments)]
pub(super) async fn replay(
    store: &dyn DeviceControlStore,
    registry: &ConnectionRegistry,
    owner_id: Uuid,
    controller_device_id: Uuid,
    controller_connection_id: Uuid,
    target_device_id: DeviceId,
    command_id: CommandId,
) -> Result<(), CommandError> {
    let lifecycle = store
        .load_command(owner_id, target_device_id, command_id)
        .await
        .map_err(|_| CommandError {
            code: "persistence_unavailable",
        })?;
    send(
        registry,
        owner_id,
        controller_device_id,
        controller_connection_id,
        "command.received",
        &CommandReceived {
            command_id,
            received_at: timestamp(OffsetDateTime::now_utc()),
            duplicate: true,
        },
    )?;
    if let Some(result) = lifecycle.and_then(|lifecycle| lifecycle.result) {
        send(
            registry,
            owner_id,
            controller_device_id,
            controller_connection_id,
            "command.result",
            &result,
        )?;
    }
    Ok(())
}

/// Persists one terminal result, treating store failures as a conflict outcome.
pub(super) async fn complete(
    store: &dyn DeviceControlStore,
    owner_id: Uuid,
    target_device_id: DeviceId,
    result: CommandResult,
) -> StoreOutcome {
    store
        .complete_command(owner_id, target_device_id, result)
        .await
        .unwrap_or(StoreOutcome::Conflict)
}

/// Serializes and sends one bounded frame to one exact connection generation.
pub(super) fn send<T: serde::Serialize>(
    registry: &ConnectionRegistry,
    owner_id: Uuid,
    device_id: Uuid,
    connection_id: Uuid,
    kind: &'static str,
    payload: &T,
) -> Result<(), CommandError> {
    registry
        .send_to(
            owner_id,
            device_id,
            connection_id,
            OutboundFrame {
                kind,
                payload: serde_json::to_value(payload).map_err(|_| CommandError {
                    code: "invalid_payload",
                })?,
            },
        )
        .then_some(())
        .ok_or(CommandError {
            code: "target_offline",
        })
}

/// Computes the idempotency fingerprint over the validated client request.
pub(super) fn fingerprint(command: &DeviceCommand) -> Result<[u8; 32], serde_json::Error> {
    Ok(Sha256::digest(serde_json::to_vec(command)?).into())
}

/// Builds a terminal failure with the default bounded message.
pub(super) fn terminal(
    command_id: &CommandId,
    request_id: &str,
    code: &'static str,
) -> CommandResult {
    terminal_message(
        command_id,
        request_id,
        code,
        "Device command did not complete.",
    )
}

/// Builds a terminal failure with a fixed message; the message must never echo a stream URI.
pub(super) fn terminal_message(
    command_id: &CommandId,
    request_id: &str,
    code: &'static str,
    message: &'static str,
) -> CommandResult {
    CommandResult {
        command_id: *command_id,
        status: CommandStatus::Failed,
        completed_at: timestamp(OffsetDateTime::now_utc()),
        error: Some(DomainError {
            code: code.into(),
            message: message.into(),
            request_id: request_id.into(),
            details: Default::default(),
        }),
    }
}

/// Formats a server clock value as the protocol timestamp string.
pub(crate) fn timestamp(value: OffsetDateTime) -> Timestamp {
    Timestamp::parse(value.format(&Rfc3339).expect("RFC3339 format is valid"))
        .expect("server timestamp is valid")
}

/// Converts a domain validation failure into its non-enumerating protocol error.
pub(super) fn validation_error(error: ValidationError) -> CommandError {
    CommandError { code: error.code() }
}
