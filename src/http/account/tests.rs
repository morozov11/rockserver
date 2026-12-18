//! Unit tests for account HTTP request validation.

use super::browser::validated_device_display_name;

#[test]
fn device_name_validation_trims_but_rejects_empty_control_and_overlong_values() {
    assert_eq!(
        validated_device_display_name("  Living room PC  "),
        Some("Living room PC")
    );
    assert_eq!(validated_device_display_name("Rock\nCast"), None);
    assert_eq!(validated_device_display_name(&"a".repeat(129)), None);
}
