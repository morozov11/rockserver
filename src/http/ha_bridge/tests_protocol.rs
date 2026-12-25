//! Unit tests for protocol bounds, token rules and default timeout values.

use std::time::Duration;

use super::super::{
    protocol::{
        MAX_ERROR_CODE_CHARS, MAX_RECORDING_BYTE_SIZE, MAX_RECORDING_DURATION_MS, hex_sha256,
        parse_sha256, recording_ready_report, valid_byte_size, valid_error_code,
        valid_reported_duration_ms,
    },
    types::RecordingBridgeTimeouts,
};

#[test]
fn default_recording_timeouts_match_documented_values() {
    let timeouts = RecordingBridgeTimeouts::default();
    assert_eq!(timeouts.ready, Duration::from_secs(10));
    assert_eq!(timeouts.commit, Duration::from_secs(10));
    assert_eq!(timeouts.settings_read, Duration::from_secs(2));
    assert_eq!(timeouts.outbound_send, Duration::from_secs(10));
}

#[test]
fn ready_report_bounds_accept_exact_edges_and_reject_overflow_or_zero() {
    let sha_hex = hex_sha256(&[0xab; 32]);
    assert_eq!(sha_hex.len(), 64);
    assert_eq!(parse_sha256(&sha_hex), Some([0xab; 32]));
    assert_eq!(parse_sha256(&"AB".repeat(32)), Some([0xab; 32]));

    for invalid_sha in [
        "a".repeat(63),
        "a".repeat(65),
        "z".repeat(64),
        String::new(),
    ] {
        assert_eq!(parse_sha256(&invalid_sha), None);
    }

    assert_eq!(valid_byte_size(1), Some(1));
    assert_eq!(
        valid_byte_size(MAX_RECORDING_BYTE_SIZE),
        Some(MAX_RECORDING_BYTE_SIZE)
    );
    assert_eq!(valid_byte_size(0), None);
    assert_eq!(valid_byte_size(-1), None);
    assert_eq!(valid_byte_size(MAX_RECORDING_BYTE_SIZE + 1), None);

    assert_eq!(valid_reported_duration_ms(1), Some(1));
    assert_eq!(
        valid_reported_duration_ms(i64::from(MAX_RECORDING_DURATION_MS)),
        Some(MAX_RECORDING_DURATION_MS)
    );
    assert_eq!(valid_reported_duration_ms(0), None);
    assert_eq!(valid_reported_duration_ms(-1), None);
    assert_eq!(
        valid_reported_duration_ms(i64::from(MAX_RECORDING_DURATION_MS) + 1),
        None
    );

    assert_eq!(
        recording_ready_report(1, &sha_hex, 1,).map(|ready| (ready.byte_size, ready.duration_ms)),
        Some((1, 1))
    );
    assert!(
        recording_ready_report(
            MAX_RECORDING_BYTE_SIZE,
            &sha_hex,
            i64::from(MAX_RECORDING_DURATION_MS),
        )
        .is_some()
    );
    assert!(recording_ready_report(0, &sha_hex, 1).is_none());
    assert!(recording_ready_report(MAX_RECORDING_BYTE_SIZE + 1, &sha_hex, 1).is_none());
    assert!(recording_ready_report(1, &sha_hex, 0).is_none());
    assert!(
        recording_ready_report(1, &sha_hex, i64::from(MAX_RECORDING_DURATION_MS) + 1).is_none()
    );
}

#[test]
fn error_discard_code_accepts_exactly_64_bytes_and_rejects_65_or_invalid_chars() {
    let max = "a".repeat(MAX_ERROR_CODE_CHARS);
    let over = "a".repeat(MAX_ERROR_CODE_CHARS + 1);
    assert!(valid_error_code(&max));
    assert!(!valid_error_code(&over));
    assert!(!valid_error_code(""));
    assert!(valid_error_code("disk_full-2"));
    assert!(!valid_error_code("Disk_full"));
    assert!(!valid_error_code("disk full"));
    assert!(!valid_error_code("disk/full"));
    assert!(!valid_error_code("disk\nfull"));
}
