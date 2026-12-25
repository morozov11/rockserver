//! Shared strict query parsing and bounded formatting helpers for browser read endpoints.

use axum::{
    http::{StatusCode, Uri},
    response::Response,
};
use serde_json::json;
use time::{OffsetDateTime, format_description::well_known::Rfc3339};

use super::transport::error_response;

/// Optional page controls parsed from an owner-scoped browser query string.
pub(super) type ParsedPageQuery = (Option<usize>, Option<usize>, Option<String>);

/// Inclusive page bounds and whether a station filter is accepted.
pub(super) struct PageQueryRules {
    pub(super) max_limit: usize,
    pub(super) max_offset: usize,
    pub(super) allow_station_id: bool,
}

/// Parses `limit`, `offset`, and an optional `station_id` from one percent-encoded query.
///
/// Empty `&` segments are ignored; every non-empty key/value must have valid percent escapes
/// and decode to valid UTF-8. Unknown, duplicate, malformed, or out-of-range values fail.
pub(super) fn parse_page_query<F>(
    uri: &Uri,
    rules: PageQueryRules,
    valid_station_id: F,
) -> Result<ParsedPageQuery, ()>
where
    F: Fn(&str) -> bool,
{
    let mut limit = None;
    let mut offset = None;
    let mut station_id = None;
    if let Some(query) = uri.query() {
        for pair in query.split('&') {
            if pair.is_empty() {
                continue;
            }
            let (raw_key, raw_value) = pair.split_once('=').unwrap_or((pair, ""));
            let key = decode_component(raw_key)?;
            let value = decode_component(raw_value)?;
            match key.as_str() {
                "limit" => {
                    if limit.is_some() {
                        return Err(());
                    }
                    limit = Some(parse_bounded_integer(&value, 1, rules.max_limit)?);
                }
                "offset" => {
                    if offset.is_some() {
                        return Err(());
                    }
                    offset = Some(parse_bounded_integer(&value, 0, rules.max_offset)?);
                }
                "station_id" if rules.allow_station_id => {
                    if station_id.is_some() || !valid_station_id(&value) {
                        return Err(());
                    }
                    station_id = Some(value);
                }
                _ => return Err(()),
            }
        }
    }
    Ok((limit, offset, station_id))
}

/// Parses a decimal query integer with a strict digit-only syntax and inclusive bounds.
pub(super) fn parse_bounded_integer(
    value: &str,
    minimum: usize,
    maximum: usize,
) -> Result<usize, ()> {
    if value.is_empty() || !value.bytes().all(|byte| byte.is_ascii_digit()) {
        return Err(());
    }
    let parsed = value.parse::<usize>().map_err(|_| ())?;
    (minimum..=maximum)
        .contains(&parsed)
        .then_some(parsed)
        .ok_or(())
}

/// Strictly decodes one `application/x-www-form-urlencoded` component as UTF-8.
fn decode_component(raw: &str) -> Result<String, ()> {
    let bytes = raw.as_bytes();
    let mut decoded = Vec::with_capacity(bytes.len());
    let mut index = 0;
    while index < bytes.len() {
        match bytes[index] {
            b'+' => {
                decoded.push(b' ');
                index += 1;
            }
            b'%' => {
                let high = *bytes.get(index + 1).ok_or(())?;
                let low = *bytes.get(index + 2).ok_or(())?;
                decoded.push((hex_value(high)? << 4) | hex_value(low)?);
                index += 3;
            }
            byte => {
                decoded.push(byte);
                index += 1;
            }
        }
    }
    String::from_utf8(decoded).map_err(|_| ())
}

fn hex_value(byte: u8) -> Result<u8, ()> {
    match byte {
        b'0'..=b'9' => Ok(byte - b'0'),
        b'a'..=b'f' => Ok(byte - b'a' + 10),
        b'A'..=b'F' => Ok(byte - b'A' + 10),
        _ => Err(()),
    }
}

/// Builds the shared invalid-query response contract.
pub(super) fn malformed_request(request_id: &str) -> Response {
    error_response(
        StatusCode::BAD_REQUEST,
        "malformed_request",
        "Query parameters are invalid.",
        request_id,
        json!({}),
    )
}

/// Formats a validated timestamp as RFC 3339 without panicking on unexpected values.
pub(super) fn format_rfc3339(instant: OffsetDateTime) -> Result<String, ()> {
    instant.format(&Rfc3339).map_err(|_| ())
}
