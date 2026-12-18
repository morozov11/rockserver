use super::*;

#[test]
fn default_configuration_has_six_curated_pc_cards() {
    let cards = default_pc_cards();
    assert_eq!(cards.len(), 6);
    let ids: Vec<_> = cards.iter().map(|card| card.public_id.as_str()).collect();
    assert_eq!(
        ids,
        [
            "pc.cpu_usage",
            "pc.cpu_temperature",
            "pc.gpu_temperature",
            "pc.gpu_load",
            "pc.memory_usage",
            "pc.disk_usage"
        ]
    );
    assert!(cards.iter().all(|card| card.label.chars().count() <= 128));
    assert!(
        cards
            .iter()
            .all(|card| card.entity_id.starts_with("sensor."))
    );
}

#[test]
fn environment_selection_chooses_subset_and_overrides_entity_without_logging_ids() {
    let config = DashboardConfig::from_lookup(|name| {
        (name == PC_SENSORS_ENV).then(|| "cpu_usage,memory_usage:sensor.custom_memory".to_owned())
    });
    let cards = config.pc_cards();
    assert_eq!(cards.len(), 2);
    assert_eq!(cards[0].public_id, "pc.cpu_usage");
    assert_eq!(cards[0].entity_id, "sensor.192_168_31_77_cpu_usage");
    assert_eq!(cards[1].public_id, "pc.memory_usage");
    assert_eq!(cards[1].entity_id, "sensor.custom_memory");
}

#[test]
fn invalid_or_over_limit_selection_falls_back_to_defaults() {
    for raw in [
        "unknown_alias",
        "cpu_usage,cpu_usage",
        "cpu_usage:switch.bad",
        "cpu_usage,cpu_usage,cpu_usage,cpu_usage,cpu_usage,cpu_usage,cpu_usage,cpu_usage,cpu_usage",
    ] {
        let config =
            DashboardConfig::from_lookup(|name| (name == PC_SENSORS_ENV).then(|| raw.to_owned()));
        assert_eq!(config.pc_cards(), default_pc_cards().as_slice());
    }
}
