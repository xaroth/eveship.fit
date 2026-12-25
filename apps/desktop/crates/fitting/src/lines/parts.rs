//! What the tooltips of modules, drones and fighters share.

use esf_data::eve;
use esf_dogma_engine::{FitItem, ItemResult};

use super::Line;
use crate::{
    Simulation,
    format::{Rounding, number},
};

/// What the website shows for a value that is not there.
const MISSING: &str = "\u{2013}";

const DAMAGES: [&str; 4] = ["emDamage", "thermalDamage", "kineticDamage", "explosiveDamage"];

/// At most `decimals` decimals, without trailing zeros.
pub(super) use crate::format::short;

pub(super) fn fixed(value: f64, decimals: usize) -> String {
    number(value, decimals, Rounding::Nearest)
}

pub(super) fn percent(value: f64, decimals: usize) -> String {
    format!("{}%", short(value, decimals))
}

/// In meters below 10 km, in kilometers above.
pub(super) fn range(value: f64) -> String {
    if value < 10_000.0 { format!("{} m", short(value, 0)) } else { format!("{} km", short(value / 1000.0, 0)) }
}

pub(super) fn seconds(milliseconds: f64, decimals: usize) -> String {
    format!("{}s", short(milliseconds / 1000.0, decimals))
}

/// "0" without decimals when there is none.
pub(super) fn damage_per_second(value: f64) -> String {
    if value == 0.0 { "0".to_owned() } else { fixed(value, 1) }
}

pub(super) fn or_missing(value: Option<f64>, format: impl FnOnce(f64) -> String) -> String {
    value.map_or_else(|| MISSING.to_owned(), format)
}

/// An item of a fit, to write the lines of.
#[derive(Clone, Copy)]
pub(super) struct Item<'a> {
    pub simulation: &'a Simulation,
    pub fitted: &'a FitItem,
    pub result: &'a ItemResult,
}

impl<'a> Item<'a> {
    pub fn new(simulation: &'a Simulation, index: usize) -> Option<Self> {
        let fitted = simulation.fit().items.get(index)?;
        Some(Self { simulation, fitted, result: simulation.calculation.items.get(index)? })
    }

    pub fn kind(self) -> Option<eve::Type<'a>> {
        self.simulation.game().sde.get_type(self.fitted.type_id)
    }

    pub fn group_name(self) -> Option<&'a str> {
        let game = self.simulation.game();
        Some(game.group(self.kind()?.group_id())?.name())
    }

    pub fn effect(self, id: i32) -> Option<eve::DogmaEffect<'a>> {
        self.simulation.game().sde.get_dogma_effect(id)
    }

    pub fn effects(self) -> impl Iterator<Item = eve::DogmaEffect<'a>> {
        let effects = self.kind().and_then(|kind| kind.dogma_effects()).into_iter().flatten();
        effects.filter_map(move |effect| self.effect(effect.effect_id()))
    }

    pub fn has_effect(self, name: &str) -> bool {
        self.effects().any(|effect| effect.name() == name)
    }

    pub fn default_effect(self) -> Option<eve::DogmaEffect<'a>> {
        let effects = self.kind()?.dogma_effects()?;
        self.effect(effects.iter().find(|effect| effect.is_default())?.effect_id())
    }

    pub fn attribute(self, name: &str) -> Option<f64> {
        self.read(self.result, name)
    }

    /// An attribute of the loaded charge.
    pub fn charge(self, name: &str) -> Option<f64> {
        self.read(self.result.charge.as_deref()?, name)
    }

    fn read(self, result: &ItemResult, name: &str) -> Option<f64> {
        let id = self.simulation.game().sde.attribute_name_to_id(name)?;
        result.attributes.get(&id).map(|attribute| attribute.value)
    }

    fn definition(self, name: &str) -> Option<eve::DogmaAttribute<'a>> {
        let sde = &self.simulation.game().sde;
        sde.get_dogma_attribute(sde.attribute_name_to_id(name)?)
    }

    fn attribute_name(self, id: i32) -> Option<&'a str> {
        Some(self.simulation.game().sde.get_dogma_attribute(id)?.name())
    }

    pub fn display_name(self, name: &str) -> &'a str {
        self.definition(name).and_then(|attribute| attribute.display_name()).unwrap_or_default()
    }

    /// With the unit EVE gives the attribute, for those that need no conversion.
    pub fn with_unit(self, name: &str, value: f64, decimals: usize) -> String {
        let unit = self.definition(name).and_then(|attribute| {
            let units = self.simulation.game().sde.root().dogma_units()?;
            units.iter().find(|unit| unit.id() == attribute.unit_id())?.display_name()
        });
        match unit.filter(|unit| !unit.is_empty()) {
            Some(unit) => format!("{} {unit}", short(value, decimals)),
            None => short(value, decimals),
        }
    }

    /// The range of an effect, by the attributes the effect names for it.
    pub fn effect_range(self, effect: eve::DogmaEffect<'_>, label: &str, falloff_label: &str) -> Option<Line> {
        let optimal_name = self.attribute_name(effect.range_attribute_id())?;
        let falloff_name = || self.attribute_name(effect.falloff_attribute_id());
        // Where EVE shows another falloff than the one the effect names.
        let falloff_name = match effect.name() {
            "shipModuleAncillaryRemoteArmorRepairer"
            | "shipScan"
            | "structureEnergyNeutralizerFalloff"
            | "structureModuleEffectECM"
            | "structureModuleEffectRemoteSensorDampener"
            | "structureModuleEffectTargetPainter"
            | "structureModuleEffectWeaponDisruption" => None,
            "targetDisintegratorAttack" => Some("falloff"),
            _ => falloff_name(),
        };
        let optimal = self.attribute(optimal_name);
        let within = format!("within {}", or_missing(optimal, range));
        // A falloff of 1 m or less counts as none.
        let falloff = falloff_name.and_then(|name| self.attribute(name)).filter(|&falloff| falloff > 1.0);
        Some(match falloff {
            Some(falloff) => {
                let total = range(falloff + optimal.unwrap_or(0.0));
                let rows = vec![format!("{falloff_label} within {total}"), format!("Optimal range {within}")];
                Line::Text { icon: "maxRange", rows }
            }
            None => Line::new("maxRange", format!("{label} {within}")),
        })
    }

    /// How far the loaded missile flies.
    pub fn flight_range(self) -> Option<String> {
        let velocity = self.charge("maxVelocity").filter(|&value| value != 0.0)?;
        let flight_time = self.charge("explosionDelay").filter(|&value| value != 0.0)?;
        let target_range = self.charge("maxFOFTargetRange").unwrap_or(f64::INFINITY);
        Some(range((velocity * flight_time / 1000.0).min(target_range)))
    }

    /// The damage of the item or its charge, per damage type.
    pub fn damage_types(self, charge: bool, multiplier: f64) -> Vec<Line> {
        let damages: Vec<(&'static str, String)> = DAMAGES
            .into_iter()
            .filter_map(|name| {
                let value = if charge { self.charge(name) } else { self.attribute(name) };
                let value = value.filter(|&value| value != 0.0)?;
                Some((name, format!("{} HP", short(value * multiplier, 0))))
            })
            .collect();
        match &damages[..] {
            [] => Vec::new(),
            [(name, text)] => vec![Line::new(name, format!("{text} {}", self.display_name(name)))],
            _ => vec![
                Line::Heading("Damage caused".to_owned()),
                Line::Values { title: None, icon: None, values: damages },
            ],
        }
    }

    pub fn tracking(self) -> Option<Line> {
        let value = self.attribute("trackingSpeed").filter(|&value| value != 0.0)?;
        let name = self.display_name("trackingSpeed");
        Some(Line::new("trackingSpeed", format!("{name}: {}", fixed(value, 2))))
    }

    /// Like "200 m³ per 60s (3.3 m³/s)".
    pub fn mining_amount(self) -> Line {
        let amount = self.attribute("miningAmount");
        let duration = self.attribute("duration");
        let rate = |amount| format!("{} m\u{b3}/s", fixed(amount / (duration.unwrap_or(0.0) / 1000.0), 1));
        let text = format!(
            "{} per {} ({})",
            or_missing(amount, |value| format!("{} m\u{b3}", short(value, 0).replace(',', ""))),
            or_missing(duration, |value| seconds(value, 1)),
            or_missing(amount, rate),
        );
        Line::new("miningAmount", text)
    }
}
