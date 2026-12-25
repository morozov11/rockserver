//! Bounded wire frames and validators for Home Assistant bridge protocols v1 and v2.

use serde::{Deserialize, Deserializer};
use serde_json::json;
use uuid::Uuid;

use crate::{
    ha_bridge::{SensorReading, WeatherReading},
    recording::{OutputFormat, SourceCodec, StorageMode},
};

use super::types::RecordingReady;

/// Presence-aware optional JSON field: distinguishes absent, explicit `null`, and a value.
#[derive(Default)]
pub(super) enum Present<T> {
    #[default]
    Absent,
    Null,
    Value(T),
}

impl<'de, T> Deserialize<'de> for Present<T>
where
    T: Deserialize<'de>,
{
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: Deserializer<'de>,
    {
        Ok(match Option::<T>::deserialize(deserializer)? {
            Some(value) => Self::Value(value),
            None => Self::Null,
        })
    }
}

/// Maximum accepted inbound text frame size from a bridge.
pub(super) const MAX_FRAME_BYTES: usize = 65_536;
/// Anti-abuse text frame allowance per integration per minute.
pub(super) const MAX_FRAMES_PER_MINUTE: usize = 60;
/// Heartbeat interval advertised in both welcome versions.
pub(super) const HEARTBEAT_SECONDS: u64 = 30;
/// Maximum payload bytes in one server-to-bridge recording binary frame.
pub(super) const MAX_RECORDING_CHUNK_BYTES: usize = 16 * 1024;
/// Version byte of the server-to-bridge recording binary frame header.
pub(super) const RECORDING_BINARY_VERSION: u8 = 1;
/// Upper bound for a reported recording duration (24 hours in milliseconds).
pub(super) const MAX_RECORDING_DURATION_MS: i32 = 24 * 60 * 60 * 1000;
/// Upper bound for a reported final recording size (1 GiB).
pub(super) const MAX_RECORDING_BYTE_SIZE: i64 = 1024 * 1024 * 1024;
/// Maximum length of a bounded bridge error/discard reason token.
pub(super) const MAX_ERROR_CODE_CHARS: usize = 64;

/// Parsed strict inbound text message accepted from a Home Assistant bridge.
#[derive(Deserialize)]
#[serde(tag = "type", deny_unknown_fields)]
pub(super) enum Incoming {
    #[serde(rename = "integration.hello")]
    Hello {
        protocol_version: u8,
        #[serde(default)]
        recording_capabilities: Present<Vec<String>>,
    },
    #[serde(rename = "integration.snapshot")]
    Snapshot {
        revision: u64,
        sensors: Vec<SensorReading>,
    },
    #[serde(rename = "integration.state")]
    State {
        revision: u64,
        sensors: Vec<SensorReading>,
    },
    #[serde(rename = "integration.weather")]
    Weather {
        revision: u64,
        weather: Box<WeatherReading>,
    },
    #[serde(rename = "integration.heartbeat")]
    Heartbeat {
        #[serde(default)]
        recording_capabilities: Present<Vec<String>>,
    },
    #[serde(rename = "recording.ready")]
    RecordingReady {
        recording_id: Uuid,
        byte_size: i64,
        sha256: String,
        duration_ms: i64,
    },
    #[serde(rename = "recording.committed")]
    RecordingCommitted { recording_id: Uuid },
    #[serde(rename = "recording.error")]
    RecordingError { recording_id: Uuid, code: String },
}

/// Recording modes a v2 bridge confirmed in its `integration.hello`.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct RecordingCapabilities {
    /// Bridge can write passthrough `.mp3`/`.aac` files under its media root.
    pub passthrough: bool,
    /// Bridge confirmed `ffmpeg` can transcode standalone Ogg input to MP3.
    pub ogg_transcode: bool,
}

impl RecordingCapabilities {
    /// Returns whether the bridge advertised the capability required for `mode`.
    pub fn supports(self, mode: StorageMode) -> bool {
        match mode {
            StorageMode::Passthrough => self.passthrough,
            StorageMode::OggTranscode => self.ogg_transcode,
        }
    }

    /// Parses a bounded unique list of known capability labels; rejects duplicates and unknowns.
    pub(super) fn parse(values: &[String]) -> Option<Self> {
        if values.len() > 2 {
            return None;
        }
        let mut capabilities = Self::default();
        for value in values {
            if value.len() > 32 {
                return None;
            }
            match value.as_str() {
                "passthrough" if !capabilities.passthrough => capabilities.passthrough = true,
                "ogg_transcode" if !capabilities.ogg_transcode => {
                    capabilities.ogg_transcode = true;
                }
                _ => return None,
            }
        }
        Some(capabilities)
    }
}

/// Builds the v1 `integration.welcome` frame without recording fields.
pub(super) fn welcome_v1_frame(
    integration_id: Uuid,
    epoch: Uuid,
    allowed_sensors: &[String],
    weather_entity: &str,
) -> serde_json::Value {
    json!({
        "type": "integration.welcome",
        "protocol_version": 1,
        "integration_id": integration_id,
        "epoch": epoch,
        "allowed_sensors": allowed_sensors,
        "weather_entity": weather_entity,
        "max_frame_bytes": MAX_FRAME_BYTES,
        "heartbeat_seconds": HEARTBEAT_SECONDS,
    })
}

/// Builds the v2 `integration.welcome` frame with recording capability and setting.
pub(super) fn welcome_v2_frame(
    integration_id: Uuid,
    epoch: Uuid,
    allowed_sensors: &[String],
    weather_entity: &str,
    recording_enabled: bool,
) -> serde_json::Value {
    json!({
        "type": "integration.welcome",
        "protocol_version": 2,
        "integration_id": integration_id,
        "epoch": epoch,
        "allowed_sensors": allowed_sensors,
        "weather_entity": weather_entity,
        "max_frame_bytes": MAX_FRAME_BYTES,
        "heartbeat_seconds": HEARTBEAT_SECONDS,
        "capabilities": ["recordings"],
        "recording_enabled": recording_enabled,
    })
}

/// Parses an exactly 64-character hexadecimal SHA-256 digest.
pub(super) fn parse_sha256(value: &str) -> Option<[u8; 32]> {
    if value.len() != 64 {
        return None;
    }
    let mut digest = [0_u8; 32];
    let bytes = value.as_bytes();
    for index in 0..32 {
        let high = hex_nibble(bytes[index * 2])?;
        let low = hex_nibble(bytes[index * 2 + 1])?;
        digest[index] = (high << 4) | low;
    }
    Some(digest)
}

fn hex_nibble(byte: u8) -> Option<u8> {
    match byte {
        b'0'..=b'9' => Some(byte - b'0'),
        b'a'..=b'f' => Some(byte - b'a' + 10),
        b'A'..=b'F' => Some(byte - b'A' + 10),
        _ => None,
    }
}

/// Formats a SHA-256 digest as lowercase 64-character hexadecimal.
pub(super) fn hex_sha256(bytes: &[u8; 32]) -> String {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let mut output = String::with_capacity(64);
    for byte in bytes {
        output.push(HEX[(byte >> 4) as usize] as char);
        output.push(HEX[(byte & 0x0f) as usize] as char);
    }
    output
}

/// Validates a bounded opaque lower-case reason/code token used on the wire.
pub(super) fn valid_error_code(value: &str) -> bool {
    !value.is_empty()
        && value.len() <= MAX_ERROR_CODE_CHARS
        && value.bytes().all(|byte| {
            byte.is_ascii_lowercase() || byte.is_ascii_digit() || matches!(byte, b'_' | b'-')
        })
}

/// Validates a positive bounded recording report duration.
pub(super) fn valid_reported_duration_ms(value: i64) -> Option<i32> {
    (1..=i64::from(MAX_RECORDING_DURATION_MS))
        .contains(&value)
        .then_some(value as i32)
}

/// Validates a positive bounded recording byte size.
pub(super) fn valid_byte_size(value: i64) -> Option<i64> {
    (1..=MAX_RECORDING_BYTE_SIZE)
        .contains(&value)
        .then_some(value)
}

/// Validates and converts an inbound `recording.ready` payload.
pub(super) fn recording_ready_report(
    byte_size: i64,
    sha256: &str,
    duration_ms: i64,
) -> Option<RecordingReady> {
    Some(RecordingReady {
        byte_size: valid_byte_size(byte_size)?,
        sha256: parse_sha256(sha256)?,
        duration_ms: valid_reported_duration_ms(duration_ms)?,
    })
}

/// Encodes a server-to-bridge recording binary chunk frame.
///
/// Layout: `[version u8 = 1][recording_id 16 bytes][seq u32 big-endian][payload]`.
pub(super) fn encode_chunk_frame(recording_id: Uuid, seq: u32, payload: &[u8]) -> Option<Vec<u8>> {
    if payload.is_empty() || payload.len() > MAX_RECORDING_CHUNK_BYTES {
        return None;
    }
    let mut frame = Vec::with_capacity(21 + payload.len());
    frame.push(RECORDING_BINARY_VERSION);
    frame.extend_from_slice(recording_id.as_bytes());
    frame.extend_from_slice(&seq.to_be_bytes());
    frame.extend_from_slice(payload);
    Some(frame)
}

/// Serializes the `recording.start` control frame.
pub(super) fn recording_start_frame(
    recording_id: Uuid,
    relative_path: &str,
    storage_mode: StorageMode,
    source_codec: SourceCodec,
    output_format: OutputFormat,
    bitrate_bps: i32,
    started_at: &str,
) -> String {
    json!({
        "type": "recording.start",
        "recording_id": recording_id,
        "relative_path": relative_path,
        "storage_mode": storage_mode.as_str(),
        "source_codec": source_codec.as_str(),
        "output_format": output_format.as_str(),
        "mime": output_format.mime(),
        "bitrate_bps": bitrate_bps,
        "started_at": started_at,
    })
    .to_string()
}

/// Serializes the `recording.finish` control frame.
pub(super) fn recording_finish_frame(
    recording_id: Uuid,
    source_duration_ms: i32,
    expected_byte_size: Option<i64>,
    expected_sha256: Option<&[u8; 32]>,
) -> String {
    json!({
        "type": "recording.finish",
        "recording_id": recording_id,
        "source_duration_ms": source_duration_ms,
        "expected_byte_size": expected_byte_size,
        "expected_sha256": expected_sha256.map(hex_sha256),
    })
    .to_string()
}

/// Serializes the `recording.commit` control frame.
pub(super) fn recording_commit_frame(recording_id: Uuid) -> String {
    json!({"type": "recording.commit", "recording_id": recording_id}).to_string()
}

/// Serializes the `recording.discard` control frame.
pub(super) fn recording_discard_frame(recording_id: Uuid, reason: &str) -> String {
    json!({
        "type": "recording.discard",
        "recording_id": recording_id,
        "reason": reason,
    })
    .to_string()
}

/// Serializes the `recording.settings` push frame.
pub(super) fn recording_settings_frame(enabled: bool) -> String {
    json!({"type": "recording.settings", "enabled": enabled}).to_string()
}
