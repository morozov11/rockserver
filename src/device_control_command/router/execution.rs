//! Command admission, dispatch, station resolution, and timeout lifecycle.

use std::sync::Arc;

use time::OffsetDateTime;
use uuid::Uuid;

use crate::device_control::{
    CommandBody, CommandId, CommandReceived, DeviceCommand, DeviceControlStore, StoreOutcome,
    StreamSource, Timestamp,
};
use crate::device_control_presence::ConnectionRegistry;

use super::super::catalog::{ResolutionFailure, resolve_station};
use super::super::target_validation::validate_target;
use super::admission::{
    active_target, controller_connection, prepare_reservation, validate_submission,
};
use super::support::{complete, replay, send, terminal, terminal_message, timestamp};
use super::{
    CommandError, CommandRouter, InFlight, MAX_CONNECTION_IN_FLIGHT, MAX_TARGET_IN_FLIGHT,
};

/// Authenticated submission context shared by admission and delivery helpers.
struct Submission<'a> {
    registry: &'a ConnectionRegistry,
    store: &'a Arc<dyn DeviceControlStore>,
    owner_id: Uuid,
    controller_device_id: Uuid,
    controller_connection_id: Uuid,
}

impl CommandRouter {
    /// Admits one command after authentication, owner, scope, manifest and capacity checks.
    #[allow(clippy::too_many_arguments)]
    pub async fn submit(
        &self,
        registry: &ConnectionRegistry,
        store: Option<&Arc<dyn DeviceControlStore>>,
        owner_id: Uuid,
        controller_device_id: Uuid,
        controller_connection_id: Uuid,
        request_id: String,
        mut command: DeviceCommand,
    ) -> Result<(), CommandError> {
        let now = OffsetDateTime::now_utc();
        let received_at = timestamp(now);
        let controller = controller_connection(
            registry,
            owner_id,
            controller_device_id,
            controller_connection_id,
        )?;
        validate_submission(&controller, &command, &received_at)?;
        let Some(store) = store else {
            return Err(CommandError {
                code: "persistence_unavailable",
            });
        };
        let target =
            active_target(registry, store.as_ref(), owner_id, command.target.device_id).await?;
        validate_target(&command, &target.manifest)?;
        // Station resolution needs the catalog boundary; fail before any lifecycle record
        // exists so a misconfigured router stays retryable without durable noise.
        if matches!(command.body, CommandBody::PlayStation { .. }) && self.catalog.is_none() {
            return Err(CommandError {
                code: "persistence_unavailable",
            });
        }
        let submission = Submission {
            registry,
            store,
            owner_id,
            controller_device_id,
            controller_connection_id,
        };
        let Some(deadline) = self
            .reserve_or_replay(&submission, &mut command, now)
            .await?
        else {
            return Ok(());
        };
        self.ensure_capacity(&submission, &command, &request_id)
            .await?;
        self.begin_delivery(
            &submission,
            target.connection_id,
            &mut command,
            received_at,
            deadline,
            request_id,
        )
        .await
    }

    /// Reserves the command or replays an idempotent retry; `None` means replay was sent.
    async fn reserve_or_replay(
        &self,
        submission: &Submission<'_>,
        command: &mut DeviceCommand,
        now: OffsetDateTime,
    ) -> Result<Option<OffsetDateTime>, CommandError> {
        let (reservation, deadline) = prepare_reservation(command, now)?;
        let outcome = submission
            .store
            .reserve_command(submission.owner_id, command.target.device_id, reservation)
            .await
            .map_err(|_| CommandError {
                code: "persistence_unavailable",
            })?;
        match outcome {
            StoreOutcome::Accepted => Ok(Some(deadline)),
            StoreOutcome::Replay => {
                replay(
                    submission.store.as_ref(),
                    submission.registry,
                    submission.owner_id,
                    submission.controller_device_id,
                    submission.controller_connection_id,
                    command.target.device_id,
                    command.command_id,
                )
                .await?;
                Ok(None)
            }
            StoreOutcome::Conflict => Err(CommandError {
                code: "duplicate_command",
            }),
            _ => Err(CommandError { code: "forbidden" }),
        }
    }

    /// Tracks the admitted command and runs receipt, resolution, dispatch, and timeout scheduling.
    async fn begin_delivery(
        &self,
        submission: &Submission<'_>,
        target_connection_id: Uuid,
        command: &mut DeviceCommand,
        received_at: Timestamp,
        deadline: OffsetDateTime,
        request_id: String,
    ) -> Result<(), CommandError> {
        self.insert_in_flight(submission, target_connection_id, command, &request_id);
        send(
            submission.registry,
            submission.owner_id,
            submission.controller_device_id,
            submission.controller_connection_id,
            "command.received",
            &CommandReceived {
                command_id: command.command_id,
                received_at,
                duplicate: false,
            },
        )?;
        if !self
            .resolve_station_for_dispatch(
                submission.registry,
                submission.store.as_ref(),
                command,
                &request_id,
            )
            .await
        {
            return Ok(());
        }
        if !self
            .dispatch_to_target(
                submission.registry,
                submission.store.as_ref(),
                submission.owner_id,
                command,
                target_connection_id,
                &request_id,
            )
            .await
        {
            return Ok(());
        }
        self.schedule_timeout(
            submission.registry.clone(),
            Arc::clone(submission.store),
            command.command_id,
            deadline,
            request_id,
        );
        Ok(())
    }

    /// Records one admitted command in the in-flight map for its exact target generation.
    fn insert_in_flight(
        &self,
        submission: &Submission<'_>,
        target_connection_id: Uuid,
        command: &DeviceCommand,
        request_id: &str,
    ) {
        let in_flight = InFlight {
            owner_id: submission.owner_id,
            controller_device_id: submission.controller_device_id,
            controller_connection_id: submission.controller_connection_id,
            target_device_id: command.target.device_id,
            target_connection_id,
            request_id: request_id.to_owned(),
        };
        self.state
            .lock()
            .expect("command router mutex is not poisoned")
            .insert(command.command_id, in_flight);
    }

    /// Rejects capacity overflow, persists its terminal result, and returns the error to report.
    async fn ensure_capacity(
        &self,
        submission: &Submission<'_>,
        command: &DeviceCommand,
        request_id: &str,
    ) -> Result<(), CommandError> {
        let over_capacity = {
            let state = self
                .state
                .lock()
                .expect("command router mutex is not poisoned");
            state
                .values()
                .filter(|item| item.controller_connection_id == submission.controller_connection_id)
                .count()
                >= MAX_CONNECTION_IN_FLIGHT
                || state
                    .values()
                    .filter(|item| item.target_device_id == command.target.device_id)
                    .count()
                    >= MAX_TARGET_IN_FLIGHT
        };
        if !over_capacity {
            return Ok(());
        }
        let _ = complete(
            submission.store.as_ref(),
            submission.owner_id,
            command.target.device_id,
            terminal(&command.command_id, request_id, "too_many_in_flight"),
        )
        .await;
        Err(CommandError {
            code: "too_many_in_flight",
        })
    }

    /// Resolves a `station.play_station` body for target delivery; terminal failures return false.
    async fn resolve_station_for_dispatch(
        &self,
        registry: &ConnectionRegistry,
        store: &dyn DeviceControlStore,
        command: &mut DeviceCommand,
        request_id: &str,
    ) -> bool {
        let CommandBody::PlayStation { station_id } = command.body.clone() else {
            return true;
        };
        let Some(catalog) = self.catalog.clone() else {
            self.finish(
                registry,
                store,
                command.command_id,
                terminal(&command.command_id, request_id, "persistence_unavailable"),
            )
            .await;
            return false;
        };
        match resolve_station(catalog.as_ref(), &station_id).await {
            Ok(station) => {
                // Server-side station resolution replaces the delivery body only; the
                // controller-visible lifecycle and fingerprint stay on the original request.
                command.body = CommandBody::PlayStream {
                    source: StreamSource::RockserverCatalog,
                    station_id: Some(station_id),
                    station: Some(station.presentation),
                    stream_uri: station.stream_uri,
                };
                true
            }
            Err(failure) => {
                let (code, message) = match failure {
                    ResolutionFailure::Invalid(message) => ("invalid_payload", message),
                    ResolutionFailure::Unavailable => {
                        ("persistence_unavailable", "Station catalog is unavailable.")
                    }
                };
                self.finish(
                    registry,
                    store,
                    command.command_id,
                    terminal_message(&command.command_id, request_id, code, message),
                )
                .await;
                false
            }
        }
    }

    /// Dispatches the prepared command to the target connection, failing it when undeliverable.
    async fn dispatch_to_target(
        &self,
        registry: &ConnectionRegistry,
        store: &dyn DeviceControlStore,
        owner_id: Uuid,
        command: &DeviceCommand,
        target_connection_id: Uuid,
        request_id: &str,
    ) -> bool {
        if send(
            registry,
            owner_id,
            command.target.device_id.0,
            target_connection_id,
            "device.command",
            command,
        )
        .is_ok()
        {
            return true;
        }
        self.finish(
            registry,
            store,
            command.command_id,
            terminal(&command.command_id, request_id, "target_offline"),
        )
        .await;
        false
    }

    /// Spawns the single deadline task that fails the command if no target result arrives.
    fn schedule_timeout(
        &self,
        registry: ConnectionRegistry,
        store: Arc<dyn DeviceControlStore>,
        command_id: CommandId,
        deadline: OffsetDateTime,
        request_id: String,
    ) {
        let router = self.clone();
        tokio::spawn(async move {
            let remaining = std::time::Duration::try_from(deadline - OffsetDateTime::now_utc())
                .unwrap_or_default();
            tokio::time::sleep_until(tokio::time::Instant::from_std(
                std::time::Instant::now() + remaining,
            ))
            .await;
            router
                .finish(
                    &registry,
                    store.as_ref(),
                    command_id,
                    terminal(&command_id, &request_id, "command_timeout"),
                )
                .await;
        });
    }
}
