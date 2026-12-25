//! Drones and fighters.

use super::{
    Line,
    parts::{Item, damage_per_second, fixed, or_missing, range, short},
};
use crate::Simulation;

impl Simulation {
    /// What the tooltip of a drone says.
    pub fn drone_lines(&self, index: usize) -> Vec<Line> {
        let Some(item) = Item::new(self, index) else { return Vec::new() };
        let mut lines = Vec::new();
        lines.extend(item.default_effect().and_then(|effect| item.effect_range(effect, "Range", "Range")));
        let dps = item.attribute("damagePerSecondWithoutReload").unwrap_or(0.0);
        lines.push(Line::new("damageMultiplier", format!("Damage Per Second {}", damage_per_second(dps))));
        lines.extend(item.damage_types(false, 1.0));
        if item.group_name() == Some("Mining Drone") {
            lines.push(item.mining_amount());
        }
        lines.extend(item.tracking());
        let bandwidth =
            or_missing(item.attribute("droneBandwidthUsed"), |value| format!("{} Mbit/sec", short(value, 1)));
        lines.push(Line::new("droneBandwidthUsed", format!("Bandwidth Needed {bandwidth}")));
        lines
    }

    /// What the tooltip of a fighter squadron says: the abilities of the first and third slot, and its targeting.
    pub fn fighter_lines(&self, index: usize) -> Vec<Line> {
        let Some(item) = Item::new(self, index) else { return Vec::new() };
        let mut lines = Vec::new();
        abilities(item, &mut lines);
        let target_range = or_missing(item.attribute("maxTargetRange"), range);
        lines.push(Line::new("maxTargetRange", format!("Maximum Targeting Range: {target_range}")));
        let resolution = or_missing(item.attribute("scanResolution"), |value| format!("{} mm", fixed(value, 1)));
        lines.push(Line::new("scanResolution", format!("Scan Resolution: {resolution}")));
        let radius = or_missing(item.attribute("signatureRadius"), |value| format!("{} m", fixed(value, 1)));
        lines.push(Line::new("signatureRadius", format!("Signature Radius: {radius}")));
        lines
    }
}

fn abilities(item: Item, lines: &mut Vec<Line>) {
    let root = item.simulation.game().sde.root();
    let Some(known) = root.fighter_abilities() else { return };
    let Some(abilities) = item.kind().and_then(|kind| kind.fighter_abilities()) else { return };
    for ability in abilities.iter().filter(|ability| ability.slot() != 1) {
        let Some(ability) = known.iter().find(|one| one.id() == ability.ability_id()) else { continue };
        let Some(effect) = item.effect(ability.effect_id()) else { continue };
        // The damage per second of one fighter.
        let damage = match effect.name() {
            "fighterAbilityAttackM" => Some("fighterAbilityAttackMissileDamagePerSecond"),
            "fighterAbilityMissiles" => Some("fighterAbilityMissilesDamagePerSecond"),
            _ => None,
        };
        if let Some(damage) = damage {
            let dps = item.attribute(damage).unwrap_or(0.0) * f64::from(item.fitted.quantity);
            let text = format!("{} - Damage Per Second {}", ability.name(), damage_per_second(dps));
            lines.push(Line::new("damageMultiplier", text));
        }
        lines.extend(item.effect_range(effect, "Optimal range", "Falloff range"));
    }
}
