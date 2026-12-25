use std::collections::BTreeMap;

use esf_dogma_engine::{GroupLimit, Resource, Rule, SlotKind, Target, Violation};

use crate::Simulation;

/// What is wrong with a fit, as texts, in the groups EVE shows it in.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Violations {
    pub errors: Vec<String>,
    /// It flies, but may get in trouble.
    pub notices: Vec<String>,
    /// The skills missing, each once.
    pub skills: Vec<String>,
}

impl Simulation {
    pub fn violations(&self) -> Violations {
        let mut found = Violations::default();
        let mut skills = BTreeMap::new();
        for violation in self.calculation.violations.iter().flatten() {
            match violation.rule {
                Rule::Skill { type_id, required, .. } => {
                    let level = skills.entry(type_id).or_insert(required);
                    *level = required.max(*level);
                }
                // The hangar of a structure holds anything.
                Rule::Resource { resource: Resource::CargoBay, .. } if self.is_structure() => {}
                Rule::Resource { resource, .. } if is_notice(resource) => found.notices.push(self.describe(violation)),
                _ => found.errors.push(self.describe(violation)),
            }
        }
        found.skills = skills
            .into_iter()
            .map(|(skill, level)| {
                let level = ["", "I", "II", "III", "IV", "V"].get(usize::from(level)).unwrap_or(&"");
                format!("{} {level}", self.name(skill))
            })
            .collect();
        found
    }

    fn name(&self, type_id: i32) -> &str {
        self.game().type_name(type_id).unwrap_or("Unknown")
    }

    fn describe(&self, violation: &Violation) -> String {
        let item = match violation.target {
            Target::Item { index } | Target::Charge { index } => self.fit().items.get(index),
            Target::Ship => None,
        };
        let module = item.map_or("", |item| self.name(item.type_id));
        let charge = item.and_then(|item| item.charge.as_ref()).map_or("", |charge| self.name(charge.type_id));
        let subject = if matches!(violation.target, Target::Charge { .. }) { charge } else { module };
        match violation.rule {
            Rule::Resource { resource: Resource::ChargeCapacity, .. } => format!("{charge}: too big for {module}"),
            Rule::Resource { resource, .. } => resource_text(resource).to_owned(),
            Rule::Slots { slot, .. } => format!("Too many {}", rack_items(slot)),
            Rule::WrongSlot { expected } => format!("{subject}: goes in {}", slot_name(expected)),
            Rule::NotAModule => format!("{subject}: not a module"),
            Rule::NotADrone => format!("{subject}: not a drone"),
            Rule::NotAFighter => format!("{subject}: not a fighter"),
            Rule::NotAnImplant => format!("{subject}: not an implant"),
            Rule::SlotTaken => format!("{subject}: slot already taken"),
            Rule::WrongSlotIndex { expected } => format!("{subject}: goes in slot {expected}"),
            Rule::SubsystemTaken => format!("{subject}: another subsystem covers the same part of the ship"),
            Rule::NoPilot => format!("{subject}: only works on a ship"),
            Rule::RigSize { .. } => format!("{subject}: rig size does not match the ship"),
            Rule::ShipRestricted => format!("{subject}: cannot be fitted to this ship"),
            Rule::CapitalItem => format!("{subject}: needs a capital ship"),
            Rule::StructureItem => format!("{subject}: only fits on a structure"),
            Rule::ShipItem => format!("{subject}: does not fit on a structure"),
            Rule::MaxGroup { group_id, limit, allowed, .. } => {
                let limit = match limit {
                    GroupLimit::Fitted => "fitted",
                    GroupLimit::Online => "online",
                    GroupLimit::Active => "active",
                };
                let group = self.game().group(group_id).map_or("Unknown", |group| group.name());
                format!("{subject}: only {allowed} {group} can be {limit}")
            }
            Rule::MaxType { allowed, .. } => format!("{subject}: only {allowed} can be fitted"),
            Rule::NotAHull => {
                format!("{}: not a ship, structure, container or deployable", self.name(self.fit().ship.type_id))
            }
            Rule::NotAMode => {
                let mode = self.fit().ship.mode.map_or("", |mode| self.name(mode));
                format!("{mode}: not a mode of this ship")
            }
            Rule::NotASkill { type_id } => format!("{}: not a skill", self.name(type_id)),
            Rule::ChargeGroup => format!("{charge}: cannot be loaded in {module}"),
            Rule::ChargeSize { .. } => format!("{charge}: wrong size for {module}"),
            // Of a later version of the engine.
            _ => format!("{subject}: cannot be fitted"),
        }
    }
}

fn is_notice(resource: Resource) -> bool {
    !matches!(resource, Resource::Cpu | Resource::Powergrid | Resource::Calibration | Resource::ChargeCapacity)
}

fn resource_text(resource: Resource) -> &'static str {
    match resource {
        Resource::Cpu => "CPU overloaded",
        Resource::Powergrid => "Powergrid overloaded",
        Resource::Calibration => "Calibration overloaded",
        Resource::CargoBay => "Cargo hold overloaded",
        Resource::DroneBay => "Drone bay overloaded",
        Resource::DroneBandwidth => "Drone bandwidth overloaded",
        Resource::FighterBay => "Fighter bay overloaded",
        Resource::LaunchedDrones => "Too many drones launched",
        Resource::FighterTubes => "Too many fighters launched",
        Resource::LightFighterTubes => "Too many light fighters launched",
        Resource::SupportFighterTubes => "Too many support fighters launched",
        Resource::HeavyFighterTubes => "Too many heavy fighters launched",
        Resource::ChargeCapacity => "Charge too big",
    }
}

fn rack_items(slot: SlotKind) -> &'static str {
    match slot {
        SlotKind::High => "high slot modules",
        SlotKind::Medium => "medium slot modules",
        SlotKind::Low => "low slot modules",
        SlotKind::Rig => "rigs",
        SlotKind::Subsystem => "subsystems",
        SlotKind::Service => "service modules",
        SlotKind::Turret => "turrets",
        SlotKind::Launcher => "launchers",
    }
}

fn slot_name(slot: SlotKind) -> &'static str {
    match slot {
        SlotKind::High => "a high slot",
        SlotKind::Medium => "a medium slot",
        SlotKind::Low => "a low slot",
        SlotKind::Rig => "a rig slot",
        SlotKind::Subsystem => "a subsystem slot",
        SlotKind::Service => "a service slot",
        SlotKind::Turret => "a turret hardpoint",
        SlotKind::Launcher => "a launcher hardpoint",
    }
}
