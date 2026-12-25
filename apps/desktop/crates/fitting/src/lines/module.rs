use esf_dogma_engine::State;

use super::{
    Line,
    parts::{Item, fixed, or_missing, percent, range, seconds, short},
};
use crate::Simulation;

#[derive(Clone, Copy, PartialEq)]
enum Kind {
    ActivationRange,
    ArmorRepairer,
    BreacherPodLauncher,
    CapacitorBooster,
    CapacitorTransmitter,
    Cloak,
    CommandBonus,
    Compressor,
    DamageControl,
    Doomsday,
    Ecm,
    EnergyNeutralizer,
    EnergyNosferatu,
    HullRepairer,
    MaxVelocity,
    Mining,
    MiningRange,
    Missile,
    PointDefense,
    ProbeLauncher,
    RemoteShieldBooster,
    Resistance,
    ResistanceBonus,
    SensorBooster,
    ShieldBooster,
    SignatureSuppressor,
    Smartbomb,
    StasisWebifier,
    TargetPainter,
    TractorBeam,
    TrackingComputer,
    Turret,
    WarpScrambler,
    WeaponDisruptor,
}

fn of_effect(name: &str) -> Option<Kind> {
    Some(match name {
        "adaptiveArmorHardener" => Kind::Resistance,
        "armorRepair"
        | "fueledArmorRepair"
        | "shipModuleAncillaryRemoteArmorRepairer"
        | "ShipModuleRemoteArmorMutadaptiveRepairer"
        | "shipModuleRemoteArmorRepairer" => Kind::ArmorRepairer,
        "cargoScan"
        | "doHacking"
        | "entosisLink"
        | "moduleBonusIndustrialInvulnerability"
        | "moduleBonusWarfareLinkArmor"
        | "moduleBonusWarfareLinkInfo"
        | "moduleBonusWarfareLinkMining"
        | "moduleBonusWarfareLinkShield"
        | "moduleBonusWarfareLinkSkirmish"
        | "moduleTitanEffectGenerator"
        | "salvaging"
        | "shipModuleAncillaryRemoteShieldBooster"
        | "shipScan"
        | "warpDisruptSphere" => Kind::ActivationRange,
        "ChainLightning" | "projectileFired" | "targetAttack" | "targetDisintegratorAttack" => Kind::Turret,
        "cloaking" | "cloakingPrototype" | "cloakingWarpSafe" => Kind::Cloak,
        "damageControl" | "emergencyHullEnergizer" => Kind::DamageControl,
        "debuffLance"
        | "doomsdayBeamDOT"
        | "doomsdayConeDOT"
        | "doomsdaySlash"
        | "lightningWeapon"
        | "superWeaponAmarr"
        | "superWeaponCaldari"
        | "superWeaponGallente"
        | "superWeaponMinmatar" => Kind::Doomsday,
        "ECMBurstJammer" | "remoteECMFalloff" | "structureModuleEffectECM" => Kind::Ecm,
        "empWave" => Kind::Smartbomb,
        "energyNeutralizerFalloff" | "structureEnergyNeutralizerFalloff" => Kind::EnergyNeutralizer,
        "energyNosferatuFalloff" => Kind::EnergyNosferatu,
        "fueledShieldBoosting" | "shieldBoosting" => Kind::ShieldBooster,
        "gunneryMaxRangeFalloffTrackingSpeedBonus" | "shipModuleRemoteTrackingComputer" => Kind::TrackingComputer,
        "industrialItemCompression" => Kind::Compressor,
        "miningClouds" | "miningLaser" => Kind::Mining,
        "modifyActiveArmorResonancePostPercent"
        | "modifyActiveShieldResonancePostPercent"
        | "modifyArmorResonancePostPercent"
        | "modifyShieldResonancePostPercent" => Kind::ResistanceBonus,
        "moduleBonusAfterburner" | "moduleBonusMicrowarpdrive" => Kind::MaxVelocity,
        "pointDefense" => Kind::PointDefense,
        "powerBooster" => Kind::CapacitorBooster,
        "remoteSensorBoostFalloff" | "remoteSensorDampFalloff" | "sensorBoosterActivePercentage" => Kind::SensorBooster,
        "remoteTargetPaintFalloff" => Kind::TargetPainter,
        "remoteWebifierFalloff" | "structureModuleEffectStasisWebifier" => Kind::StasisWebifier,
        "shipModuleGuidanceDisruptor" | "shipModuleTrackingDisruptor" => Kind::WeaponDisruptor,
        "shipModuleRemoteCapacitorTransmitter" => Kind::CapacitorTransmitter,
        "shipModuleRemoteHullRepairer" | "structureRepair" => Kind::HullRepairer,
        "shipModuleRemoteShieldBooster" => Kind::RemoteShieldBooster,
        "signatureRadiusBonusOnline" => Kind::SignatureSuppressor,
        "structureWarpScrambleBlockMWDWithNPCEffect" | "warpDisrupt" | "warpScrambleBlockMWDWithNPCEffect" => {
            Kind::WarpScrambler
        }
        "tractorBeamCan" => Kind::TractorBeam,
        "useMissiles" => Kind::Missile,
        _ => return None,
    })
}

/// In place of the lines of the effects, for some types and groups.
fn kinds(item: Item) -> Vec<Kind> {
    match item.kind().map(|kind| kind.name()) {
        Some("Standup Remote Sensor Dampener I") => return vec![Kind::SensorBooster],
        Some("Standup Target Painter I") => return vec![Kind::TargetPainter],
        Some("Standup Weapon Disruptor I") => return vec![Kind::WeaponDisruptor],
        _ => {}
    }
    match item.group_name() {
        Some("Breacher Pod Launchers") => vec![Kind::BreacherPodLauncher],
        Some("Citizen Mining Laser") => vec![Kind::MiningRange],
        Some("Flex Armor Hardener" | "Flex Shield Hardener") => Vec::new(),
        Some("Gang Coordinator") => vec![Kind::CommandBonus],
        Some("Scan Probe Launcher" | "Survey Probe Launcher") => vec![Kind::ProbeLauncher],
        Some("Stasis Grappler" | "Structure Disruption Battery") => vec![Kind::ActivationRange],
        _ => {
            let mut kinds = Vec::new();
            for kind in item.effects().filter_map(|effect| of_effect(effect.name())) {
                if !kinds.contains(&kind) {
                    kinds.push(kind);
                }
            }
            kinds
        }
    }
}

impl Simulation {
    /// What the tooltip of a fitted module says about what it does.
    pub fn module_lines(&self, index: usize) -> Vec<Line> {
        let Some(item) = Item::new(self, index) else { return Vec::new() };
        let mut lines = Vec::new();
        for kind in kinds(item) {
            write(item, kind, &mut lines);
        }
        lines
    }
}

fn write(item: Item, kind: Kind, lines: &mut Vec<Line>) {
    match kind {
        Kind::ActivationRange => activation_range(item, lines),
        Kind::ArmorRepairer => {
            activation_range(item, lines);
            per_cycle(item, lines, "armorDamageAmount", "HP repaired");
        }
        Kind::BreacherPodLauncher => breacher_pod_launcher(item, lines),
        Kind::CapacitorBooster => {
            cycle(item, lines, "capacitorBonus", item.charge("capacitorBonus"), "GJ", 0);
        }
        Kind::CapacitorTransmitter => {
            activation_range(item, lines);
            cycle(item, lines, "powerTransferAmount", item.attribute("powerTransferAmount"), "Points", 2);
        }
        Kind::Cloak => {
            let name = "maxVelocityModifier";
            lines.extend(item.attribute(name).map(|value| {
                Line::new(name, format!("{} {}", percent((value - 1.0) * 100.0, 0), item.display_name(name)))
            }));
        }
        Kind::CommandBonus => {
            let name = "commandBonus";
            lines.extend(
                item.attribute(name)
                    .map(|value| Line::new(name, format!("{}: {}%", item.display_name(name), fixed(value, 2)))),
            );
        }
        Kind::Compressor => {
            let within = or_missing(item.attribute("maxRange"), range);
            lines.push(Line::Info(format!("Ships in your fleet have to be within {within} to use compression.")));
        }
        Kind::DamageControl => resistances(item, lines, true),
        Kind::Doomsday => damage_lines(item, lines),
        Kind::Ecm => {
            activation_range(item, lines);
            jammer_strengths(item, lines);
        }
        Kind::EnergyNeutralizer => {
            activation_range(item, lines);
            per_cycle(item, lines, "energyNeutralizerAmount", "GJ neutralized");
        }
        Kind::EnergyNosferatu => {
            activation_range(item, lines);
            per_cycle(item, lines, "powerTransferAmount", "Points leeched");
        }
        Kind::HullRepairer => {
            activation_range(item, lines);
            per_cycle(item, lines, "structureDamageAmount", "HP");
        }
        Kind::MaxVelocity => {
            let running = matches!(item.result.state, State::Active | State::Overload);
            let with = if running { "with" } else { "without" };
            let velocity = or_missing(item.simulation.ship("maxVelocity"), |value| {
                format!("{} m/s", fixed(value, 2).replace(',', ""))
            });
            lines.push(Line::new("maxVelocity", format!("Max Velocity {with}: {velocity}")));
        }
        Kind::Mining => {
            mining_range(item, lines);
            if item.has_effect("turretFitted") && item.attribute("chargeGroup1").is_some() {
                dps(item, lines, "damageMultiplier", 1);
            }
            lines.push(item.mining_amount());
        }
        Kind::MiningRange => mining_range(item, lines),
        Kind::Missile => missile(item, lines),
        Kind::PointDefense => {
            activation_range(item, lines);
            damage(item, lines);
        }
        Kind::ProbeLauncher => {
            let name = "baseSensorStrength";
            let strength = item.charge(name);
            dps(item, lines, "launcherHardPointModifier", if strength.is_some() { 1 } else { 0 });
            lines.extend(strength.filter(|&value| value != 0.0).map(|value| {
                Line::new(name, format!("{}: {}", item.display_name(name), item.with_unit(name, value, 0)))
            }));
        }
        Kind::RemoteShieldBooster => {
            activation_range(item, lines);
            per_cycle(item, lines, "shieldBonus", "HP transported");
        }
        Kind::Resistance => resistances(item, lines, false),
        Kind::ResistanceBonus => resistance_bonus(item, lines),
        Kind::SensorBooster => {
            activation_range(item, lines);
            bonus(item, lines, "scanResolutionBonus");
            bonus(item, lines, "maxTargetRangeBonus");
            sensor_strengths(item, lines);
        }
        Kind::ShieldBooster => per_cycle(item, lines, "shieldBonus", "HP bonus"),
        Kind::SignatureSuppressor => {
            let name = "signatureSuppressorSignatureRadiusBonusPassive";
            lines.extend(item.attribute(name).map(|value| {
                Line::new(name, format!("{} {}", percent((1.0 - value) * 100.0, 0), item.display_name(name)))
            }));
        }
        Kind::Smartbomb => {
            let radius = or_missing(item.attribute("empFieldRange"), range);
            lines.push(Line::new("empFieldRange", format!("Area of Effect Radius {radius}")));
            damage_lines(item, lines);
        }
        Kind::StasisWebifier => {
            activation_range(item, lines);
            let reduction = or_missing(item.attribute("speedFactor"), |value| percent(-value, 0));
            lines.push(Line::new("speedFactor", format!("Reduces target ship's velocity by {reduction}")));
        }
        Kind::TargetPainter => {
            activation_range(item, lines);
            bonus(item, lines, "signatureRadiusBonus");
        }
        Kind::TractorBeam => {
            activation_range(item, lines);
            let name = "maxTractorVelocity";
            lines.extend(
                item.attribute(name)
                    .map(|value| Line::new(name, format!("{} m/s {}", short(value, 0), item.display_name(name)))),
            );
        }
        Kind::TrackingComputer => {
            activation_range(item, lines);
            for name in ["falloffBonus", "maxRangeBonus", "trackingSpeedBonus"] {
                let value = item.attribute(name).unwrap_or(0.0);
                lines.push(Line::new(name, format!("{}: {}", item.display_name(name), percent(value, 0))));
            }
        }
        Kind::Turret => {
            range_of_default_effect(item, lines, "Optimal range", "Falloff range");
            dps(item, lines, "damageMultiplier", 1);
            damage(item, lines);
            lines.extend(item.tracking());
        }
        Kind::WarpScrambler => {
            activation_range(item, lines);
            let name = "warpScrambleStrength";
            lines.extend(item.attribute(name).map(|value| {
                Line::new(name, format!("{}: {}", item.display_name(name), item.with_unit(name, value, 0)))
            }));
        }
        Kind::WeaponDisruptor => {
            activation_range(item, lines);
            for name in [
                "falloffBonus",
                "maxRangeBonus",
                "trackingSpeedBonus",
                "missileVelocityBonus",
                "explosionDelayBonus",
                "aoeVelocityBonus",
                "aoeCloudSizeBonus",
            ] {
                bonus(item, lines, name);
            }
        }
    }
}

/// The range of the effect a module activates.
fn range_of_default_effect(item: Item, lines: &mut Vec<Line>, label: &str, falloff_label: &str) {
    lines.extend(item.default_effect().and_then(|effect| item.effect_range(effect, label, falloff_label)));
}

fn activation_range(item: Item, lines: &mut Vec<Line>) {
    range_of_default_effect(item, lines, "Range", "Range");
}

fn mining_range(item: Item, lines: &mut Vec<Line>) {
    let label = if item.has_effect("turretFitted") { "Optimal range" } else { "Range" };
    range_of_default_effect(item, lines, label, label);
}

fn per_cycle(item: Item, lines: &mut Vec<Line>, name: &'static str, label: &str) {
    cycle(item, lines, name, item.attribute(name), label, 0);
}

/// Like "180 GJ neutralized per 12s".
fn cycle(item: Item, lines: &mut Vec<Line>, name: &'static str, amount: Option<f64>, label: &str, decimals: usize) {
    let Some(amount) = amount else { return };
    let duration = or_missing(item.attribute("duration"), |value| seconds(value, 2));
    lines.push(Line::new(name, format!("{} {label} per {duration}", fixed(amount, decimals))));
}

/// A range like "134.2-419.3" for weapons that spool up.
fn dps(item: Item, lines: &mut Vec<Line>, icon: &'static str, decimals: usize) {
    let value = item.attribute("damagePerSecondWithoutReload").unwrap_or(0.0);
    let mut text = fixed(value, decimals);
    if let Some(spool) = item.attribute("damageMultiplierBonusMax").filter(|&spool| spool != 0.0 && value != 0.0) {
        text = format!("{}-{text}", fixed(value / (1.0 + spool), decimals));
    }
    lines.push(Line::new(icon, format!("Damage Per Second {text}")));
}

/// The damage of the loaded charge, fully spooled up.
fn damage(item: Item, lines: &mut Vec<Line>) {
    let spool = item.attribute("damageMultiplierBonusMax").unwrap_or(0.0);
    let multiplier = item.attribute("damageMultiplier").unwrap_or(1.0) * (1.0 + spool);
    lines.extend(item.damage_types(true, multiplier));
}

/// Like "300 HP - EM damage".
fn damage_lines(item: Item, lines: &mut Vec<Line>) {
    for name in ["emDamage", "thermalDamage", "kineticDamage", "explosiveDamage"] {
        let value = item.attribute(name).filter(|&value| value != 0.0);
        lines.extend(
            value.map(|value| Line::new(name, format!("{} HP - {}", short(value, 0), item.display_name(name)))),
        );
    }
}

fn missile(item: Item, lines: &mut Vec<Line>) {
    if let Some(flight) = item.flight_range() {
        lines.push(if item.has_effect("launcherFitted") {
            Line::Text { icon: "maxRange", rows: vec!["Max flight range".to_owned(), flight] }
        } else {
            Line::new("maxRange", format!("Range within {flight}"))
        });
    }
    dps(item, lines, "launcherHardPointModifier", 1);
    damage(item, lines);
}

fn breacher_pod_launcher(item: Item, lines: &mut Vec<Line>) {
    lines.extend(item.flight_range().map(|flight| Line::new("maxRange", format!("Range within {flight}"))));
    lines.push(Line::new("launcherHardPointModifier", "Damage Per Second 0.0".to_owned()));
    let dot = item.charge("dotMaxDamagePerTick");
    lines.extend(dot.map(|value| Line::new("dotMaxDamagePerTick", format!("Damage Per Second {}", fixed(value, 1)))));
    let duration = item.charge("dotDuration");
    lines.extend(
        duration.map(|value| Line::new("dotDuration", format!("Damage effect duration: {}", seconds(value, 1)))),
    );
}

/// Per layer; only those it changes, unless `all`.
fn resistances(item: Item, lines: &mut Vec<Line>, all: bool) {
    const LAYERS: [(&str, &str, [&str; 4]); 3] = [
        (
            "Shield",
            "shieldCapacity",
            [
                "shieldEmDamageResonance",
                "shieldExplosiveDamageResonance",
                "shieldKineticDamageResonance",
                "shieldThermalDamageResonance",
            ],
        ),
        (
            "Armor",
            "armorHP",
            [
                "armorEmDamageResonance",
                "armorExplosiveDamageResonance",
                "armorKineticDamageResonance",
                "armorThermalDamageResonance",
            ],
        ),
        (
            "Hull",
            "hp",
            [
                "hullEmDamageResonance",
                "hullExplosiveDamageResonance",
                "hullKineticDamageResonance",
                "hullThermalDamageResonance",
            ],
        ),
    ];
    let resonance = |name| item.attribute(name).unwrap_or(1.0);
    let shown: Vec<_> =
        LAYERS.iter().filter(|(_, _, names)| all || names.iter().any(|&name| resonance(name) != 1.0)).collect();
    let with_icon = all || shown.len() > 1;
    for &&(layer, icon, names) in &shown {
        lines.push(Line::Values {
            title: Some(format!("{layer} damage resistance")),
            icon: with_icon.then_some(icon),
            values: names.map(|name| (name, format!("{}%", fixed((1.0 - resonance(name)) * 100.0, 1)))).into(),
        });
    }
}

fn resistance_bonus(item: Item, lines: &mut Vec<Line>) {
    let bonuses: Vec<(&'static str, f64)> = [
        "emDamageResistanceBonus",
        "explosiveDamageResistanceBonus",
        "kineticDamageResistanceBonus",
        "thermalDamageResistanceBonus",
    ]
    .into_iter()
    .filter_map(|name| Some((name, item.attribute(name).filter(|&value| value != 0.0)?)))
    .collect();
    match bonuses[..] {
        [] => {}
        [(name, value)] => {
            lines.push(Line::new(name, format!("{} {}", percent(value, 0), item.display_name(name))));
        }
        _ => lines.push(Line::Bonuses {
            title: "Resistance Bonus:".to_owned(),
            bonuses: bonuses.into_iter().map(|(name, value)| (name, percent(value, 1))).collect(),
        }),
    }
}

/// Like "-17% Falloff Bonus".
fn bonus(item: Item, lines: &mut Vec<Line>, name: &'static str) {
    let value = item.attribute(name).filter(|&value| value != 0.0);
    lines.extend(value.map(|value| Line::new(name, format!("{} {}", percent(value, 0), item.display_name(name)))));
}

fn sensor_strengths(item: Item, lines: &mut Vec<Line>) {
    let names = [
        "scanGravimetricStrengthPercent",
        "scanLadarStrengthPercent",
        "scanMagnetometricStrengthPercent",
        "scanRadarStrengthPercent",
    ];
    strengths(item, lines, names, |value| percent(value, 0));
}

fn jammer_strengths(item: Item, lines: &mut Vec<Line>) {
    let names = [
        "scanGravimetricStrengthBonus",
        "scanLadarStrengthBonus",
        "scanMagnetometricStrengthBonus",
        "scanRadarStrengthBonus",
    ];
    strengths(item, lines, names, |value| fixed(value, 1));
}

/// The four sensor strengths, one row each.
fn strengths(item: Item, lines: &mut Vec<Line>, names: [&str; 4], format: impl Fn(f64) -> String) {
    let rows: Vec<String> = names
        .into_iter()
        .filter_map(|name| {
            let value = item.attribute(name).filter(|&value| value != 0.0)?;
            Some(format!("{} {}", format(value), item.display_name(name)))
        })
        .collect();
    if !rows.is_empty() {
        lines.push(Line::Text { icon: "ECMResistance", rows });
    }
}
