//! Shared manifests, station fixtures, expected-command enum, and log capture.

use std::{
    io::Write,
    sync::{Arc, Mutex},
};

use rockserver::{
    device_control::{
        CATALOG_STATION_SOURCE, DeviceCapabilities, DeviceCapability, DeviceManifest, DeviceRole,
        Surface, SurfaceKind, ViewKind,
    },
    search::{RankedStation, Station, StationHealth},
};
use tracing_subscriber::fmt::MakeWriter;

/// Expected routed device command body asserted by command-intent tests.
#[derive(Clone, Copy)]
pub enum ExpectedCommand {
    /// Playback stop action.
    Stop,
    /// Playback play/resume action.
    Resume,
    /// Absolute volume level.
    Volume(u8),
    /// Relative volume delta.
    VolumeChange(i8),
}

/// Manifest of a standard radio device with playback, station, volume, and voice input.
pub fn radio_manifest() -> DeviceManifest {
    DeviceManifest {
        manifest_revision: 1,
        roles: vec![
            DeviceRole::Controller,
            DeviceRole::Player,
            DeviceRole::VoiceEndpoint,
        ],
        capabilities: DeviceCapabilities {
            revision: 1,
            items: vec![
                DeviceCapability::Playback {
                    actions: vec!["play".to_owned(), "stop".to_owned()],
                },
                DeviceCapability::Station {
                    sources: vec![CATALOG_STATION_SOURCE.to_owned()],
                },
                DeviceCapability::Volume {
                    step: 1,
                    mute: true,
                },
                DeviceCapability::VoiceInput {
                    formats: vec!["pcm16_mono_16000".to_owned()],
                },
            ],
        },
        entities: Vec::new(),
        surfaces: vec![Surface {
            surface_id: "voice.main".to_owned(),
            kind: SurfaceKind::Voice,
            label: "Voice".to_owned(),
            views: Vec::new(),
        }],
    }
}

/// Manifest of a future firmware that declares playback navigation actions.
pub fn navigating_manifest() -> DeviceManifest {
    let mut manifest = radio_manifest();
    let Some(DeviceCapability::Playback { actions }) = manifest
        .capabilities
        .items
        .iter_mut()
        .find(|capability| matches!(capability, DeviceCapability::Playback { .. }))
    else {
        panic!("radio manifest must contain a playback capability");
    };
    actions.extend(["next".to_owned(), "previous".to_owned()]);
    manifest
}

/// Manifest of a dashboard-capable display with no local sensor entities.
pub fn dashboard_manifest() -> DeviceManifest {
    let mut manifest = radio_manifest();
    manifest.roles.push(DeviceRole::DisplaySurface);
    manifest.capabilities.items.push(DeviceCapability::Display {
        views: vec![ViewKind::Text, ViewKind::NowPlaying, ViewKind::SensorGrid],
        max_items: 8,
        max_text_length: 128,
    });
    manifest.surfaces.push(Surface {
        surface_id: "display.main".to_owned(),
        kind: SurfaceKind::Display,
        label: "Display".to_owned(),
        views: vec![ViewKind::Text, ViewKind::NowPlaying, ViewKind::SensorGrid],
    });
    manifest
}

/// Builds `count` ranked fixture stations named `station-1` through `station-{count}`.
pub fn stations(count: usize) -> Vec<RankedStation> {
    (1..=count)
        .map(|index| RankedStation {
            station: Station {
                id: format!("station-{index}"),
                name: format!("Station {index}"),
                stream_url: format!("https://streams.example.com/{index}.mp3"),
                homepage_url: None,
                favicon_url: None,
                tags: vec!["rock".to_owned()],
                language: None,
                country_code: None,
                codec: Some("MP3".to_owned()),
                bitrate_kbps: Some(128),
                health: StationHealth::Healthy,
            },
            score: 0.9,
            reason: "fixture".to_owned(),
            total_matches: None,
        })
        .collect()
}

/// In-memory tracing writer for asserting that sensitive text is not logged.
#[derive(Clone, Default)]
pub struct LogWriter(pub Arc<Mutex<Vec<u8>>>);

impl<'a> MakeWriter<'a> for LogWriter {
    type Writer = LogSink;

    fn make_writer(&'a self) -> Self::Writer {
        LogSink(Arc::clone(&self.0))
    }
}

/// Tracing sink that appends formatted log bytes to the shared buffer.
pub struct LogSink(Arc<Mutex<Vec<u8>>>);

impl Write for LogSink {
    fn write(&mut self, buffer: &[u8]) -> std::io::Result<usize> {
        self.0.lock().unwrap().extend_from_slice(buffer);
        Ok(buffer.len())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}
