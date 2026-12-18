//! Server-configurable PC card subset for dashboard snapshots.

use std::env;

use crate::ha_bridge::valid_entity_id;

/// Environment variable selecting the ordered `alias[:sensor.entity_id]` PC card subset.
pub const PC_SENSORS_ENV: &str = "ROCKSERVER_DASHBOARD_PC_SENSORS";

/// One configured PC card mapped to a private HA native entity ID.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct PcCardSpec {
    /// Stable public card ID emitted in payloads.
    pub public_id: String,
    /// Bounded human-readable card label.
    pub label: String,
    /// Private HA entity ID used only inside server-side reads.
    pub entity_id: String,
    /// Expected unit symbol used only for unavailable placeholders.
    pub unit: String,
}

/// Dashboard read-model configuration.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct DashboardConfig {
    pc_cards: Vec<PcCardSpec>,
}

impl Default for DashboardConfig {
    fn default() -> Self {
        Self::new(default_pc_cards())
    }
}

impl DashboardConfig {
    /// Builds a configuration with the supplied PC card specs; callers keep them bounded.
    pub fn new(pc_cards: Vec<PcCardSpec>) -> Self {
        Self { pc_cards }
    }

    /// Loads the optional PC sensor selection from the environment, falling back safely.
    pub fn from_env() -> Self {
        Self::from_lookup(|name| env::var(name).ok())
    }

    /// Loads configuration through an injectable lookup for deterministic tests.
    pub fn from_lookup(lookup: impl Fn(&str) -> Option<String>) -> Self {
        let Some(raw) = lookup(PC_SENSORS_ENV).filter(|value| !value.trim().is_empty()) else {
            return Self::default();
        };
        match parse_pc_cards(&raw) {
            Some(cards) => Self::new(cards),
            None => {
                tracing::warn!(
                    env = PC_SENSORS_ENV,
                    "invalid dashboard PC sensor selection; using default cards"
                );
                Self::default()
            }
        }
    }

    /// Returns the configured PC cards in deterministic output order.
    pub fn pc_cards(&self) -> &[PcCardSpec] {
        &self.pc_cards
    }
}

/// Default six Glances CPU, GPU, memory and disk cards from the dashboard plan.
pub fn default_pc_cards() -> Vec<PcCardSpec> {
    vec![
        card("pc.cpu_usage", "CPU", "sensor.192_168_31_77_cpu_usage", "%"),
        card(
            "pc.cpu_temperature",
            "CPU temp",
            "sensor.192_168_31_77_tctl_temperature",
            "°C",
        ),
        card(
            "pc.gpu_temperature",
            "GPU temp",
            "sensor.192_168_31_77_amd_gpu_gpu_amd0_temperature",
            "°C",
        ),
        card(
            "pc.gpu_load",
            "GPU load",
            "sensor.192_168_31_77_amd_gpu_gpu_amd0_processor_usage",
            "%",
        ),
        card(
            "pc.memory_usage",
            "Memory",
            "sensor.192_168_31_77_memory_usage",
            "%",
        ),
        card(
            "pc.disk_usage",
            "Disk",
            "sensor.192_168_31_77_disk_usage",
            "%",
        ),
    ]
}

fn card(public_id: &str, label: &str, entity_id: &str, unit: &str) -> PcCardSpec {
    PcCardSpec {
        public_id: public_id.to_owned(),
        label: label.to_owned(),
        entity_id: entity_id.to_owned(),
        unit: unit.to_owned(),
    }
}

/// Parses `alias[:sensor.entity_id]` tokens against the curated default catalog.
///
/// Invalid, duplicate or over-limit selections return `None` so callers keep safe defaults
/// without logging private entity IDs.
fn parse_pc_cards(raw: &str) -> Option<Vec<PcCardSpec>> {
    let defaults = default_pc_cards();
    let tokens = raw
        .split(',')
        .map(str::trim)
        .filter(|token| !token.is_empty())
        .collect::<Vec<_>>();
    if tokens.is_empty() || tokens.len() > crate::dashboard::model::MAX_SECTION_ITEMS {
        return None;
    }
    let mut cards = Vec::with_capacity(tokens.len());
    for token in tokens {
        let (alias, override_entity) = match token.split_once(':') {
            Some((alias, entity)) => (alias.trim(), Some(entity.trim())),
            None => (token, None),
        };
        let alias = alias.strip_prefix("pc.").unwrap_or(alias);
        let mut spec = defaults
            .iter()
            .find(|spec| spec.public_id == format!("pc.{alias}"))
            .cloned()?;
        if let Some(entity) = override_entity {
            if !valid_entity_id(entity, "sensor.") {
                return None;
            }
            spec.entity_id = entity.to_owned();
        }
        if cards
            .iter()
            .any(|existing: &PcCardSpec| existing.public_id == spec.public_id)
        {
            return None;
        }
        cards.push(spec);
    }
    Some(cards)
}

#[cfg(test)]
#[path = "config_tests.rs"]
mod tests;
