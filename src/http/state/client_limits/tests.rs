//! Unit tests of the per-client admission buckets and limit overrides.

use std::time::{Duration, Instant};

use super::{
    ClientRateLimits, MAX_CLIENT_SCOPE_BUCKETS, PublicLimit, PublicLimitState, bounded_limit_value,
    client_bucket_admitted,
};

#[test]
fn client_bucket_admits_within_and_rejects_beyond_the_per_minute_cap() {
    let mut state = PublicLimitState::default();
    let limit = PublicLimit {
        requests: 2,
        burst: 2,
    };
    let now = Instant::now();
    assert!(client_bucket_admitted(
        &mut state, "search", "client-a", limit, now
    ));
    assert!(client_bucket_admitted(
        &mut state, "search", "client-a", limit, now
    ));
    assert!(!client_bucket_admitted(
        &mut state, "search", "client-a", limit, now
    ));
    // Other clients keep their own bucket.
    assert!(client_bucket_admitted(
        &mut state, "search", "client-b", limit, now
    ));
    // The window slides: one minute later the same client is admitted again.
    assert!(client_bucket_admitted(
        &mut state,
        "search",
        "client-a",
        limit,
        now + Duration::from_secs(61)
    ));
}

#[test]
fn client_bucket_overflow_collapses_spoofed_scopes() {
    let mut state = PublicLimitState::default();
    let limit = PublicLimit {
        requests: 1,
        burst: 1,
    };
    let now = Instant::now();
    for index in 0..MAX_CLIENT_SCOPE_BUCKETS {
        let scope = format!("spoofed-{index}");
        assert!(
            client_bucket_admitted(&mut state, "search", &scope, limit, now),
            "scope {index} must be admitted while capacity remains"
        );
    }
    // Beyond the cap every unseen scope shares one bucket: the first wins,
    // the second is rejected regardless of its distinct scope string.
    let first = client_bucket_admitted(&mut state, "search", "spoofed-extra-1", limit, now);
    let second = client_bucket_admitted(&mut state, "search", "spoofed-extra-2", limit, now);
    assert!(first, "the overflow bucket accepts its first request");
    assert!(!second, "the overflow bucket rejects further requests");
}

#[test]
fn bounded_limit_values_reject_malformed_and_out_of_range_values() {
    assert_eq!(bounded_limit_value(Some("30")), Some(30));
    assert_eq!(bounded_limit_value(Some(" 30 ")), Some(30));
    assert_eq!(bounded_limit_value(None), None);
    for invalid in ["", "abc", "0", "10001", "-1"] {
        assert_eq!(
            bounded_limit_value(Some(invalid)),
            None,
            "value {invalid:?} must keep the default"
        );
    }
}

#[test]
fn client_rate_limits_defaults_stay_below_the_anonymous_budgets() {
    let defaults = ClientRateLimits::defaults();
    assert_eq!(defaults.search.requests, 30);
    assert_eq!(defaults.voice_stream.requests, 4);
    assert_eq!(defaults.voice_command.requests, 8);
    for limit in [
        defaults.search,
        defaults.voice_stream,
        defaults.voice_command,
    ] {
        assert_eq!(limit.requests, limit.burst);
    }
}
