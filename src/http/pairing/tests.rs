//! Serialization tests for browser-safe pairing DTOs.

use super::dto::PairingPreviewDto;

#[test]
fn pairing_preview_serializes_only_browser_safe_context() {
    let value = serde_json::to_value(PairingPreviewDto {
        request_id: "00000000-0000-0000-0000-000000000000".into(),
        device_display_name: "RockCast — This PC".into(),
        device_type: "rockcast_windows".into(),
        app_version: None,
        verification_phrase: "AMBER-FJORD".into(),
        short_code: "A1B2C3D4".into(),
        expires_at: "2030-01-01T00:00:00Z".into(),
        status: "pending",
        account_display_name: Some("Alex's Rock account".into()),
    })
    .unwrap();
    assert_eq!(value["status"], "pending");
    assert!(value.get("desktop_token").is_none());
    assert!(value.get("approval_secret").is_none());
    assert!(value.get("credential_id").is_none());
    assert!(value.get("device_secret").is_none());
}
