//! Unit tests for safe recording relative path generation.

use time::{Date, UtcOffset};

use super::*;
use crate::recording::fixtures::ts;

fn assert_safe(path: &str, format: OutputFormat) {
    assert!(!path.is_empty());
    assert!(!path.starts_with('/'));
    assert!(!path.contains('\\'));
    assert!(!path.contains(':'));
    assert!(!path.chars().any(char::is_control));
    assert!(path.ends_with(format.extension()));
    assert!(path.split('/').all(|segment| {
        !segment.is_empty()
            && segment != "."
            && segment != ".."
            && segment
                .chars()
                .all(|ch| ch.is_ascii_alphanumeric() || matches!(ch, '-' | '.' | '_'))
    }));
    assert!(path.chars().count() <= MAX_RELATIVE_PATH_CHARS);
    assert_eq!(validate_relative_path(path, format), Ok(()));
}

#[test]
fn paths_are_safe_for_hostile_titles_and_stations() {
    let id = uuid::Uuid::from_u128(0x1234_5678_9abc_def0_1111_2222_3333_4444);
    let long_station = "s".repeat(300);
    let long_title = "t".repeat(500);
    let cases = [
        ("../../etc/passwd", "../../Artist - Title\0\n"),
        ("station:with\\slashes/../", "   "),
        ("", "Привет мир"),
        ("станция", "Трек — артист"),
        ("a/b/c", "Name: Part/Two?*|<>"),
        ("..", ".."),
        ("C:\\Windows\\System32", "CON"),
        (long_station.as_str(), long_title.as_str()),
    ];
    for (station, title) in cases {
        let path =
            build_recording_relative_path(station, title, id, ts(1_700_000_000), OutputFormat::Mp3)
                .expect("safe path");
        assert_safe(&path, OutputFormat::Mp3);
    }
    let unicode_title =
        build_recording_relative_path("станция", "Привет мир", id, ts(0), OutputFormat::Aac)
            .expect("unicode fallback is safe");
    assert_safe(&unicode_title, OutputFormat::Aac);
    assert!(unicode_title.contains("/station/"));
    assert!(unicode_title.contains("track-"));
}

#[test]
fn paths_use_full_uuid_and_differ_in_high_bits() {
    let first = uuid::Uuid::from_u128(1);
    let second = uuid::Uuid::from_u128(2);
    let high_bit_only = uuid::Uuid::from_u128(1u128 << 127 | 1);
    let time = ts(1_704_101_096);
    let a = build_recording_relative_path(
        "Station One",
        "Artist - Song",
        first,
        time,
        OutputFormat::Mp3,
    )
    .unwrap();
    let b = build_recording_relative_path(
        "Station One",
        "Artist - Song",
        second,
        time,
        OutputFormat::Mp3,
    )
    .unwrap();
    let c = build_recording_relative_path(
        "Station One",
        "Artist - Song",
        high_bit_only,
        time,
        OutputFormat::Mp3,
    )
    .unwrap();
    assert_ne!(a, b);
    assert_ne!(
        a, c,
        "ids sharing low bits but differing in high bits must differ"
    );
    assert_eq!(
        a,
        "recordings/station-one/20240101-092456-artist-song-00000000000000000000000000000001.mp3"
    );
    assert_safe(&a, OutputFormat::Mp3);
    assert_safe(&b, OutputFormat::Mp3);
    assert_safe(&c, OutputFormat::Mp3);

    let long_title = "x".repeat(1000);
    let long_station = "y".repeat(1000);
    let long =
        build_recording_relative_path(&long_station, &long_title, first, time, OutputFormat::Aac)
            .unwrap();
    assert_safe(&long, OutputFormat::Aac);
    assert!(long.chars().count() < 250);
    assert!(!long.contains(".."));
    assert!(!long.contains("//"));
}

#[test]
fn extreme_offsets_fail_without_panicking() {
    let id = uuid::Uuid::from_u128(1);
    let underflow = Date::MIN
        .midnight()
        .assume_offset(UtcOffset::from_hms(1, 0, 0).unwrap());
    let overflow = Date::MAX
        .with_time(time::Time::from_hms(23, 0, 0).unwrap())
        .assume_offset(UtcOffset::from_hms(-1, 0, 0).unwrap());
    for (instant, label) in [
        (underflow, "underflow"),
        (overflow, "overflow"),
        (Date::MIN.midnight().assume_utc(), "min utc"),
    ] {
        assert!(
            build_recording_relative_path("station", "title", id, instant, OutputFormat::Mp3)
                .is_err(),
            "{label} timestamp must be rejected without panic"
        );
    }
}
