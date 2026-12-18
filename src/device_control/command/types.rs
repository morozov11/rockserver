//! Command, target, and presentation payload types with their validation rules.

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

use super::stream_uri::validate_stream_uri;
use crate::device_control::{
    ActuatorAction, CommandId, DeviceId, Freshness, Quality, Timestamp, ValidationError,
    validation::bounded,
};

/// `media.station` source string for streams resolved by RockServer from its catalog.
pub const CATALOG_STATION_SOURCE: &str = "rockserver_catalog";
/// `media.station` source string for controller-supplied direct stream URIs.
pub const DIRECT_STATION_SOURCE: &str = "direct_stream";
/// Maximum station stream URI length accepted by the v1 command vocabulary.
pub const MAX_STREAM_URI_LENGTH: usize = 2048;

/// Bounded catalog presentation delivered only with a server-resolved station stream.
///
/// The station ID remains the playback identity. These values are display hints for a target
/// whose local catalog does not contain that ID; they never become controller-visible state.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct StationPresentation {
    /// Catalog display name for the resolved station.
    pub name: String,
    /// Optional catalog icon URL. The current catalog does not store icons and emits `None`.
    pub icon_url: Option<String>,
}

impl StationPresentation {
    /// Checks the bounded, safely fetchable presentation data attached by RockServer.
    pub(crate) fn validate(&self) -> Result<(), ValidationError> {
        bounded(&self.name, 1, 128, "station.name")?;
        if let Some(icon_url) = &self.icon_url {
            validate_stream_uri(icon_url).map_err(|_| ValidationError::InvalidPayload {
                field: "station.icon_url",
            })?;
        }
        Ok(())
    }
}

/// Explicit device, entity, or surface command target.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CommandTarget {
    pub device_id: DeviceId,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub entity_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub surface_id: Option<String>,
}
impl CommandTarget {
    /// Checks that an explicit target has at most one subtarget dimension.
    pub fn validate(&self) -> Result<(), ValidationError> {
        if self.entity_id.is_some() && self.surface_id.is_some() {
            Err(ValidationError::InvalidPayload { field: "target" })
        } else {
            Ok(())
        }
    }
}
/// Typed presentation payloads.
#[derive(Clone, Debug, PartialEq)]
pub enum Presentation {
    Text {
        text: String,
    },
    NowPlaying {
        station_id: String,
        title: String,
        subtitle: Option<String>,
    },
    SensorGrid {
        title: String,
        items: Vec<SensorCard>,
    },
}
/// One normalized card in a sensor grid.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SensorCard {
    pub entity_id: String,
    pub label: String,
    pub value: Value,
    pub unit: Option<String>,
    pub quality: Quality,
    pub freshness: Freshness,
}
impl Presentation {
    /// Checks display bounds and explicit stale/unavailable semantics.
    pub fn validate(&self) -> Result<(), ValidationError> {
        match self {
            Self::Text { text } => bounded(text, 1, 1024, "text"),
            Self::NowPlaying {
                station_id,
                title,
                subtitle,
            } => {
                bounded(station_id, 1, 128, "station_id")?;
                bounded(title, 1, 128, "title")?;
                if let Some(s) = subtitle {
                    bounded(s, 0, 256, "subtitle")?;
                }
                Ok(())
            }
            Self::SensorGrid { title, items } => {
                bounded(title, 1, 128, "title")?;
                if items.len() > 32 {
                    return Err(ValidationError::InvalidPayload { field: "items" });
                }
                for item in items {
                    bounded(&item.label, 1, 64, "label")?;
                    if item.quality == Quality::Unavailable && item.freshness == Freshness::Fresh {
                        return Err(ValidationError::InvalidPayload {
                            field: "quality/freshness",
                        });
                    }
                }
                Ok(())
            }
        }
    }
}

/// Known command payloads plus a lossless unexecutable forward extension.
#[derive(Clone, Debug, PartialEq)]
pub enum CommandBody {
    PlayStation {
        station_id: String,
    },
    /// Server-resolved or controller-supplied stream playback for a player target.
    PlayStream {
        /// Origin of the stream; only `RockserverCatalog` is server-dispatchable.
        source: StreamSource,
        /// Echo of the resolved station; required for `RockserverCatalog`.
        station_id: Option<String>,
        /// Optional server-authored presentation for catalog delivery. It is absent only while
        /// a target is rolling forward from a server that predates this additive field.
        station: Option<StationPresentation>,
        /// Validated stream URI; never logged and never echoed in errors.
        stream_uri: String,
    },
    Display {
        presentation: Presentation,
    },
    Playback {
        action: String,
    },
    /// A bounded media-volume operation supported by the v1 command vocabulary.
    Volume {
        command: VolumeCommand,
    },
    /// An allowlisted actuator action for one explicit entity target.
    Actuator {
        action: ActuatorAction,
        value: Option<f64>,
    },
    Unknown {
        name: String,
        payload: Map<String, Value>,
    },
}
/// Origin of a `station.play_stream` command body.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum StreamSource {
    /// RockServer resolved the primary catalog stream; `station_id` echoes the resolution.
    RockserverCatalog,
    /// The controller supplied a direct URI; allowed only for targets advertising it.
    DirectStream,
}
impl StreamSource {
    /// Wire value of the `source` discriminator.
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::RockserverCatalog => CATALOG_STATION_SOURCE,
            Self::DirectStream => DIRECT_STATION_SOURCE,
        }
    }
}
/// Typed volume and mute operations accepted by the v1 command vocabulary.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum VolumeCommand {
    /// Sets the absolute output level between zero and one hundred.
    SetLevel { level: u8 },
    /// Adjusts the output level by a non-zero bounded delta.
    Change { delta: i8 },
    /// Enables or disables mute explicitly.
    SetMute { muted: bool },
}
/// A command with explicit target and optional bounded deadline.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DeviceCommand {
    pub command_id: CommandId,
    pub target: CommandTarget,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub deadline_at: Option<Timestamp>,
    pub body: CommandBody,
}
impl DeviceCommand {
    /// Checks syntactic v1 command invariants at a caller-supplied receipt time.
    pub fn validate_at(&self, received_at: &Timestamp) -> Result<(), ValidationError> {
        self.target.validate()?;
        if let Some(deadline) = &self.deadline_at {
            let seconds = (deadline.instant() - received_at.instant()).whole_seconds();
            if !(0..=30).contains(&seconds) {
                return Err(ValidationError::InvalidPayload {
                    field: "deadline_at",
                });
            }
        }
        match &self.body {
            CommandBody::Unknown { .. } => Ok(()),
            CommandBody::PlayStation { station_id } => bounded(station_id, 1, 128, "station_id"),
            CommandBody::PlayStream {
                source,
                station_id,
                station,
                stream_uri,
            } => {
                match (source, station_id, station) {
                    (StreamSource::RockserverCatalog, Some(station_id), station) => {
                        bounded(station_id, 1, 128, "station_id")?;
                        if let Some(station) = station {
                            station.validate()?;
                        }
                    }
                    (StreamSource::RockserverCatalog, None, _) => {
                        return Err(ValidationError::InvalidPayload {
                            field: "station_id",
                        });
                    }
                    (StreamSource::DirectStream, Some(_), _) => {
                        return Err(ValidationError::InvalidPayload {
                            field: "station_id",
                        });
                    }
                    (StreamSource::DirectStream, None, Some(_)) => {
                        return Err(ValidationError::InvalidPayload { field: "station" });
                    }
                    (StreamSource::DirectStream, None, None) => {}
                }
                validate_stream_uri(stream_uri).map_err(|_| ValidationError::InvalidPayload {
                    field: "stream_uri",
                })
            }
            CommandBody::Display { presentation } => presentation.validate(),
            CommandBody::Playback { action }
                if ["play", "pause", "stop", "next", "previous"].contains(&action.as_str()) =>
            {
                Ok(())
            }
            CommandBody::Volume { command } => match command {
                VolumeCommand::SetLevel { .. } | VolumeCommand::SetMute { .. } => Ok(()),
                VolumeCommand::Change { delta } if *delta != 0 => Ok(()),
                VolumeCommand::Change { .. } => {
                    Err(ValidationError::InvalidPayload { field: "command" })
                }
            },
            CommandBody::Actuator { action, value } => match (action, value) {
                (ActuatorAction::SetValue, Some(value)) if value.is_finite() => Ok(()),
                (ActuatorAction::SetValue, _) | (_, Some(_)) => {
                    Err(ValidationError::InvalidPayload { field: "command" })
                }
                _ => Ok(()),
            },
            _ => Err(ValidationError::InvalidPayload { field: "command" }),
        }
    }
    /// Returns an explicit unsupported outcome for opaque extensions.
    pub fn executable(&self) -> Result<(), ValidationError> {
        if matches!(self.body, CommandBody::Unknown { .. }) {
            Err(ValidationError::UnsupportedCommand)
        } else {
            Ok(())
        }
    }
}
