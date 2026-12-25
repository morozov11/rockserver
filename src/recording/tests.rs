//! Unit tests for track-recording validation, settings, and opaque error behavior.

use async_trait::async_trait;
use time::{Duration as TimeDuration, OffsetDateTime};
use uuid::Uuid;

use super::*;

/// Builds a deterministic UTC instant from Unix seconds.
pub(super) fn ts(seconds: i64) -> OffsetDateTime {
    OffsetDateTime::UNIX_EPOCH + TimeDuration::seconds(seconds)
}

/// Builds one valid passthrough MP3 recording for mutation in tests.
pub(super) fn valid_passthrough(id: Uuid, user_id: Uuid) -> NewTrackRecording {
    NewTrackRecording {
        id,
        user_id,
        station_id: "station-a".into(),
        raw_title: "Artist - Title".into(),
        artist: Some("Artist".into()),
        title: Some("Title".into()),
        storage_mode: StorageMode::Passthrough,
        source_codec: SourceCodec::Mp3,
        output_format: OutputFormat::Mp3,
        bitrate_bps: 128_000,
        started_at: ts(100),
        ended_at: ts(160),
        duration_ms: 60_000,
        byte_size: 960_000,
        sha256: vec![7; SHA256_LEN],
        relative_path: "recordings/station-a/track.mp3".into(),
    }
}

/// Builds one valid OGG/Opus transcode recording for list tests.
fn valid_ogg_transcode(id: Uuid, user_id: Uuid) -> NewTrackRecording {
    NewTrackRecording {
        storage_mode: StorageMode::OggTranscode,
        source_codec: SourceCodec::Opus,
        output_format: OutputFormat::Mp3,
        bitrate_bps: OGG_TRANSCODE_BITRATE_BPS,
        relative_path: "recordings/station-b/track.mp3".into(),
        ..valid_passthrough(id, user_id)
    }
}

#[test]
fn constants_and_enum_labels_match_the_contract() {
    assert_eq!(MIN_RECORDING_DURATION_MS, 20_000);
    assert_eq!(OGG_TRANSCODE_BITRATE_BPS, 192_000);
    assert_eq!(DEFAULT_RECORDING_PAGE_LIMIT, 20);
    assert_eq!(MAX_RECORDING_PAGE_LIMIT, 50);
    assert_eq!(MAX_RECORDING_PAGE_OFFSET, 10_000);
    assert_eq!(MAX_RECORDING_READ_ROWS, 51);
    assert_eq!(StorageMode::Passthrough.as_str(), "passthrough");
    assert_eq!(StorageMode::OggTranscode.as_str(), "ogg_transcode");
    assert_eq!(SourceCodec::Mp3.as_str(), "mp3");
    assert_eq!(SourceCodec::Aac.as_str(), "aac");
    assert_eq!(SourceCodec::Vorbis.as_str(), "vorbis");
    assert_eq!(SourceCodec::Opus.as_str(), "opus");
    assert_eq!(OutputFormat::Mp3.as_str(), "mp3");
    assert_eq!(OutputFormat::Mp3.extension(), ".mp3");
    assert_eq!(OutputFormat::Mp3.mime(), "audio/mpeg");
    assert_eq!(OutputFormat::Aac.as_str(), "aac");
    assert_eq!(OutputFormat::Aac.extension(), ".aac");
    assert_eq!(OutputFormat::Aac.mime(), "audio/aac");
}

#[test]
fn valid_passthrough_and_transcode_formats_are_accepted() {
    let id = Uuid::from_u128(1);
    let user = Uuid::from_u128(2);
    assert_eq!(valid_passthrough(id, user).validate(), Ok(()));

    let aac = NewTrackRecording {
        source_codec: SourceCodec::Aac,
        output_format: OutputFormat::Aac,
        bitrate_bps: 96_000,
        relative_path: "recordings/station-a/track.aac".into(),
        ..valid_passthrough(id, user)
    };
    assert_eq!(aac.validate(), Ok(()));

    assert_eq!(valid_ogg_transcode(id, user).validate(), Ok(()));
    let vorbis = NewTrackRecording {
        source_codec: SourceCodec::Vorbis,
        ..valid_ogg_transcode(id, user)
    };
    assert_eq!(vorbis.validate(), Ok(()));
}

#[test]
fn validation_rejects_invalid_bounds_timestamps_and_sha() {
    let id = Uuid::from_u128(1);
    let user = Uuid::from_u128(2);
    let base = valid_passthrough(id, user);

    let mut case = base.clone();
    case.station_id = String::new();
    assert_eq!(
        case.validate(),
        Err(RecordingError::Validation("station_id"))
    );
    case.station_id = "x".repeat(MAX_STATION_ID_LEN + 1);
    assert_eq!(
        case.validate(),
        Err(RecordingError::Validation("station_id"))
    );
    case.station_id = "bad\nstation".into();
    assert_eq!(
        case.validate(),
        Err(RecordingError::Validation("station_id"))
    );

    let mut case = base.clone();
    case.raw_title = String::new();
    assert_eq!(
        case.validate(),
        Err(RecordingError::Validation("raw_title"))
    );
    case.raw_title = "x".repeat(MAX_RAW_TITLE_CHARS + 1);
    assert_eq!(
        case.validate(),
        Err(RecordingError::Validation("raw_title"))
    );
    for raw_title in ["bad\ntitle", "bad\ttitle", "bad\0title", "bad\x1ftitle"] {
        case.raw_title = raw_title.into();
        assert_eq!(
            case.validate(),
            Err(RecordingError::Validation("raw_title")),
            "raw title with control characters must be rejected"
        );
    }
    case.raw_title = "я".repeat(MAX_RAW_TITLE_CHARS);
    assert_eq!(case.validate(), Ok(()));

    let mut case = base.clone();
    case.artist = Some(String::new());
    assert_eq!(case.validate(), Err(RecordingError::Validation("artist")));
    case.artist = Some("x".repeat(MAX_TRACK_TEXT_CHARS + 1));
    assert_eq!(case.validate(), Err(RecordingError::Validation("artist")));
    case.artist = Some("bad\tartist".into());
    assert_eq!(case.validate(), Err(RecordingError::Validation("artist")));
    case.artist = None;
    case.title = Some(String::new());
    assert_eq!(case.validate(), Err(RecordingError::Validation("title")));
    case.title = Some("x".repeat(MAX_TRACK_TEXT_CHARS + 1));
    assert_eq!(case.validate(), Err(RecordingError::Validation("title")));

    let mut case = base.clone();
    case.sha256 = Vec::new();
    assert_eq!(case.validate(), Err(RecordingError::Validation("sha256")));
    case.sha256 = vec![0; SHA256_LEN - 1];
    assert_eq!(case.validate(), Err(RecordingError::Validation("sha256")));
    case.sha256 = vec![0; SHA256_LEN + 1];
    assert_eq!(case.validate(), Err(RecordingError::Validation("sha256")));
    case.sha256 = vec![0; SHA256_LEN];
    assert_eq!(case.validate(), Ok(()));

    let mut case = base.clone();
    case.ended_at = ts(99);
    assert_eq!(case.validate(), Err(RecordingError::Validation("ended_at")));
    case.ended_at = case.started_at;
    assert_eq!(case.validate(), Ok(()));

    let mut case = base.clone();
    case.duration_ms = 0;
    assert_eq!(
        case.validate(),
        Err(RecordingError::Validation("duration_ms"))
    );
    case.duration_ms = -1;
    assert_eq!(
        case.validate(),
        Err(RecordingError::Validation("duration_ms"))
    );
    case.duration_ms = 60_000;
    case.byte_size = 0;
    assert_eq!(
        case.validate(),
        Err(RecordingError::Validation("byte_size"))
    );
    case.byte_size = -1;
    assert_eq!(
        case.validate(),
        Err(RecordingError::Validation("byte_size"))
    );
    case.byte_size = 960_000;
    case.bitrate_bps = 0;
    assert_eq!(
        case.validate(),
        Err(RecordingError::Validation("bitrate_bps"))
    );
}

#[test]
fn validation_enforces_storage_mode_codec_format_and_bitrate() {
    let id = Uuid::from_u128(1);
    let user = Uuid::from_u128(2);
    let base = valid_passthrough(id, user);

    let mut case = base.clone();
    case.source_codec = SourceCodec::Vorbis;
    assert_eq!(
        case.validate(),
        Err(RecordingError::Validation("source_codec"))
    );
    case.source_codec = SourceCodec::Opus;
    assert_eq!(
        case.validate(),
        Err(RecordingError::Validation("source_codec"))
    );

    let mut case = base.clone();
    case.output_format = OutputFormat::Aac;
    assert_eq!(
        case.validate(),
        Err(RecordingError::Validation("output_format"))
    );

    let mut case = base.clone();
    case.source_codec = SourceCodec::Aac;
    assert_eq!(
        case.validate(),
        Err(RecordingError::Validation("output_format"))
    );
    case.output_format = OutputFormat::Aac;
    case.relative_path = "recordings/station-a/track.aac".into();
    assert_eq!(case.validate(), Ok(()));

    let mut case = valid_ogg_transcode(id, user);
    case.source_codec = SourceCodec::Mp3;
    assert_eq!(
        case.validate(),
        Err(RecordingError::Validation("source_codec"))
    );
    case.source_codec = SourceCodec::Aac;
    assert_eq!(
        case.validate(),
        Err(RecordingError::Validation("source_codec"))
    );

    let mut case = valid_ogg_transcode(id, user);
    case.output_format = OutputFormat::Aac;
    assert_eq!(
        case.validate(),
        Err(RecordingError::Validation("output_format"))
    );

    let mut case = valid_ogg_transcode(id, user);
    case.bitrate_bps = 128_000;
    assert_eq!(
        case.validate(),
        Err(RecordingError::Validation("bitrate_bps"))
    );
    case.bitrate_bps = OGG_TRANSCODE_BITRATE_BPS;
    assert_eq!(case.validate(), Ok(()));
}

#[test]
fn validation_rejects_unsafe_relative_paths_and_extension_mismatches() {
    assert!(validate_relative_path("recordings/station-a/track-1.mp3", OutputFormat::Mp3).is_ok());
    assert!(validate_relative_path("track.aac", OutputFormat::Aac).is_ok());

    let too_long = format!("{}.mp3", "x".repeat(MAX_RELATIVE_PATH_CHARS));
    let invalid_mp3 = [
        "",
        too_long.as_str(),
        "dir/track\n.mp3",
        "dir/track\t.mp3",
        "dir/track\0.mp3",
        "/absolute.mp3",
        "\\absolute.mp3",
        "dir\\track.mp3",
        "C:track.mp3",
        "dir/a:b.mp3",
        "../track.mp3",
        "dir/../track.mp3",
        "dir/./track.mp3",
        "dir//track.mp3",
        "track",
        "track.aac",
        "track.MP3",
    ];
    for path in invalid_mp3 {
        assert_eq!(
            validate_relative_path(path, OutputFormat::Mp3),
            Err(RecordingError::Validation("relative_path")),
            "path must be rejected: {path:?}"
        );
    }
    for path in ["track.mp3", "/track.aac", "dir/../track.aac", "track"] {
        assert_eq!(
            validate_relative_path(path, OutputFormat::Aac),
            Err(RecordingError::Validation("relative_path")),
            "AAC path must be rejected: {path:?}"
        );
    }
}

#[tokio::test]
async fn settings_require_active_integration_and_reset_on_reprovision() {
    let store = InMemoryRecordingStore::new();
    let owner = Uuid::from_u128(1);
    assert!(!store.record_tracks_enabled(owner).await.unwrap());
    assert!(!store.set_record_tracks_enabled(owner, true).await.unwrap());
    store.provision_integration(owner);
    assert!(
        !store.record_tracks_enabled(owner).await.unwrap(),
        "provisioning without an active account is a no-op"
    );
    assert!(!store.set_record_tracks_enabled(owner, true).await.unwrap());

    store.create_user(owner);
    assert!(!store.record_tracks_enabled(owner).await.unwrap());
    assert!(!store.set_record_tracks_enabled(owner, true).await.unwrap());
    store.provision_integration(owner);
    assert!(!store.record_tracks_enabled(owner).await.unwrap());
    assert!(store.set_record_tracks_enabled(owner, true).await.unwrap());
    assert!(store.record_tracks_enabled(owner).await.unwrap());
    assert!(store.set_record_tracks_enabled(owner, false).await.unwrap());
    assert!(!store.record_tracks_enabled(owner).await.unwrap());
    assert!(store.set_record_tracks_enabled(owner, true).await.unwrap());

    store.revoke_integration(owner);
    assert!(!store.record_tracks_enabled(owner).await.unwrap());
    assert!(!store.set_record_tracks_enabled(owner, true).await.unwrap());
    assert!(!store.set_record_tracks_enabled(owner, false).await.unwrap());
    assert!(!store.record_tracks_enabled(owner).await.unwrap());

    store.provision_integration(owner);
    assert!(
        !store.record_tracks_enabled(owner).await.unwrap(),
        "re-provisioning an integration resets the opt-in to disabled"
    );
}

struct FailingRecordingStore;

#[async_trait]
impl RecordingStore for FailingRecordingStore {
    async fn record_tracks_enabled(&self, _: Uuid) -> Result<bool, RecordingError> {
        Err(RecordingError::Database)
    }

    async fn set_record_tracks_enabled(&self, _: Uuid, _: bool) -> Result<bool, RecordingError> {
        Err(RecordingError::Database)
    }

    async fn insert_recording(
        &self,
        _: NewTrackRecording,
    ) -> Result<RecordingOutcome, RecordingError> {
        Err(RecordingError::Database)
    }

    async fn list_recordings_for_user(
        &self,
        _: Uuid,
        _: Option<&str>,
        _: usize,
        _: usize,
    ) -> Result<Vec<TrackRecordingListItem>, RecordingError> {
        Err(RecordingError::Database)
    }
}

#[tokio::test]
async fn failing_store_errors_are_opaque_and_do_not_leak_details() {
    let store = FailingRecordingStore;
    let owner = Uuid::from_u128(1);
    assert_eq!(
        store.record_tracks_enabled(owner).await,
        Err(RecordingError::Database)
    );
    assert_eq!(
        store.set_record_tracks_enabled(owner, true).await,
        Err(RecordingError::Database)
    );
    assert_eq!(
        store
            .insert_recording(valid_passthrough(Uuid::from_u128(9), owner))
            .await,
        Err(RecordingError::Database)
    );
    assert_eq!(
        store.list_recordings_for_user(owner, None, 20, 0).await,
        Err(RecordingError::Database)
    );
    assert_eq!(
        RecordingError::Database.to_string(),
        "track recording persistence unavailable"
    );
    assert_eq!(
        RecordingError::Validation("sha256").to_string(),
        "track recording validation failed: sha256"
    );
}
