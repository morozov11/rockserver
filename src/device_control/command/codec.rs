//! Wire serialization and deserialization for command bodies.

use serde::{
    Deserialize, Deserializer, Serialize, Serializer,
    de::{DeserializeOwned, Error as _},
};
use serde_json::{Map, Value};

use super::types::{
    CATALOG_STATION_SOURCE, CommandBody, DIRECT_STATION_SOURCE, Presentation, StreamSource,
    VolumeCommand,
};
use crate::device_control::{ActuatorAction, foundation::EXTENSION_NAME, validation::namespaced};

impl Serialize for CommandBody {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        let value = match self {
            Self::PlayStation { station_id } => {
                serde_json::json!({"name":"station.play_station","station_id":station_id})
            }
            Self::PlayStream {
                source,
                station_id,
                station,
                stream_uri,
            } => {
                let mut value = match station_id {
                    Some(station_id) => serde_json::json!({
                    "name":"station.play_stream",
                    "source":source.as_str(),
                    "station_id":station_id,
                    "stream_uri":stream_uri
                    }),
                    None => serde_json::json!({
                    "name":"station.play_stream",
                    "source":source.as_str(),
                    "stream_uri":stream_uri
                    }),
                };
                if let Some(station) = station {
                    value["station"] = serde_json::json!({
                        "name": station.name,
                        "icon_url": station.icon_url,
                    });
                }
                value
            }
            Self::Playback { action } => serde_json::json!({"name":format!("playback.{action}")}),
            Self::Volume { command } => match command {
                VolumeCommand::SetLevel { level } => {
                    serde_json::json!({"name":"volume.set_volume","level":level})
                }
                VolumeCommand::Change { delta } => {
                    serde_json::json!({"name":"volume.change_volume","delta":delta})
                }
                VolumeCommand::SetMute { muted } => {
                    serde_json::json!({"name":"volume.set_mute","muted":muted})
                }
            },
            Self::Actuator { action, value } => match action {
                ActuatorAction::TurnOn | ActuatorAction::TurnOff => {
                    serde_json::json!({"name": action})
                }
                ActuatorAction::SetValue => serde_json::json!({"name": action, "value": value}),
            },
            Self::Display { presentation } => match presentation {
                Presentation::Text { text } => {
                    serde_json::json!({"name":"display.show_text","text":text})
                }
                Presentation::NowPlaying {
                    station_id,
                    title,
                    subtitle,
                } => {
                    serde_json::json!({"name":"display.show_view","view":"now_playing","station_id":station_id,"title":title,"subtitle":subtitle})
                }
                Presentation::SensorGrid { title, items } => {
                    serde_json::json!({"name":"display.show_view","view":"sensor_grid","title":title,"items":items})
                }
            },
            Self::Unknown { payload, .. } => Value::Object(payload.clone()),
        };
        value.serialize(s)
    }
}

impl<'de> Deserialize<'de> for CommandBody {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let m = Map::<String, Value>::deserialize(d)?;
        let name = m
            .get("name")
            .and_then(Value::as_str)
            .ok_or_else(|| D::Error::custom("missing command name"))?;
        decode_command(name, &m)
    }
}

/// Reads one required typed field from a command object.
fn required<T: DeserializeOwned, E: serde::de::Error>(
    m: &Map<String, Value>,
    key: &str,
) -> Result<T, E> {
    let value = m
        .get(key)
        .cloned()
        .ok_or_else(|| E::custom(format!("missing {key}")))?;
    serde_json::from_value(value).map_err(E::custom)
}

/// Decodes the known command names and preserves namespaced extensions as opaque payloads.
fn decode_command<E: serde::de::Error>(
    name: &str,
    m: &Map<String, Value>,
) -> Result<CommandBody, E> {
    let body = match name {
        "station.play_station" => CommandBody::PlayStation {
            station_id: required(m, "station_id")?,
        },
        "station.play_stream" => decode_play_stream(m)?,
        "display.show_text" => CommandBody::Display {
            presentation: Presentation::Text {
                text: required(m, "text")?,
            },
        },
        "display.show_view" => decode_display(m)?,
        n if n.starts_with("playback.") => CommandBody::Playback {
            action: n.trim_start_matches("playback.").into(),
        },
        "volume.set_volume" => CommandBody::Volume {
            command: VolumeCommand::SetLevel {
                level: required(m, "level")?,
            },
        },
        "volume.change_volume" => CommandBody::Volume {
            command: VolumeCommand::Change {
                delta: required(m, "delta")?,
            },
        },
        "volume.set_mute" => CommandBody::Volume {
            command: VolumeCommand::SetMute {
                muted: required(m, "muted")?,
            },
        },
        "entity.turn_on" => CommandBody::Actuator {
            action: ActuatorAction::TurnOn,
            value: None,
        },
        "entity.turn_off" => CommandBody::Actuator {
            action: ActuatorAction::TurnOff,
            value: None,
        },
        "entity.set_value" => CommandBody::Actuator {
            action: ActuatorAction::SetValue,
            value: Some(required(m, "value")?),
        },
        _ if namespaced(name) => CommandBody::Unknown {
            name: name.into(),
            payload: m.clone(),
        },
        _ => return Err(E::custom(EXTENSION_NAME)),
    };
    Ok(body)
}

/// Decodes a stream playback body while enforcing source-specific station fields.
fn decode_play_stream<E: serde::de::Error>(m: &Map<String, Value>) -> Result<CommandBody, E> {
    let source = match m.get("source").and_then(Value::as_str) {
        Some(CATALOG_STATION_SOURCE) => StreamSource::RockserverCatalog,
        Some(DIRECT_STATION_SOURCE) => StreamSource::DirectStream,
        _ => return Err(E::custom("invalid stream source")),
    };
    let station_id = match source {
        StreamSource::RockserverCatalog => Some(required(m, "station_id")?),
        // The direct-stream variant must not claim a catalog station.
        StreamSource::DirectStream if m.contains_key("station_id") => {
            return Err(E::custom("invalid station echo"));
        }
        StreamSource::DirectStream => None,
    };
    let station = match source {
        StreamSource::RockserverCatalog => m
            .get("station")
            .cloned()
            .map(serde_json::from_value)
            .transpose()
            .map_err(E::custom)?,
        // Direct-stream commands must not claim a catalog presentation.
        StreamSource::DirectStream if m.contains_key("station") => {
            return Err(E::custom("invalid station presentation"));
        }
        StreamSource::DirectStream => None,
    };
    Ok(CommandBody::PlayStream {
        source,
        station_id,
        station,
        stream_uri: required(m, "stream_uri")?,
    })
}

/// Decodes the bounded display views accepted by the v1 command vocabulary.
fn decode_display<E: serde::de::Error>(m: &Map<String, Value>) -> Result<CommandBody, E> {
    let presentation = match m.get("view").and_then(Value::as_str) {
        Some("sensor_grid") => Presentation::SensorGrid {
            title: required(m, "title")?,
            items: required(m, "items")?,
        },
        Some("now_playing") => Presentation::NowPlaying {
            station_id: required(m, "station_id")?,
            title: required(m, "title")?,
            subtitle: m
                .get("subtitle")
                .cloned()
                .map(serde_json::from_value)
                .transpose()
                .map_err(E::custom)?,
        },
        _ => return Err(E::custom("invalid display view")),
    };
    Ok(CommandBody::Display { presentation })
}
