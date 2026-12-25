use std::fmt;

use esf_dogma_engine::Slot;

use crate::{Game, Rack, Simulation, Usage, game::category};

const SHIP_MODIFIERS: i32 = 1306;
/// `subSystemSlot` numbers the subsystem slots from here, as EVE's inventory flags do.
const FIRST_SUBSYSTEM_FLAG: i32 = 125;
/// In m³; anything larger only goes on capital ships.
const CAPITAL_VOLUME: f32 = 3500.0;

/// The effects that put a module in a rack.
const RACK_EFFECTS: [(i32, Rack); 5] =
    [(12, Rack::High), (13, Rack::Medium), (11, Rack::Low), (2663, Rack::Rig), (6306, Rack::Service)];

/// Which tubes a squadron of fighters takes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FighterKind {
    Light,
    Support,
    Heavy,
}

impl FighterKind {
    pub const ALL: [Self; 3] = [Self::Light, Self::Support, Self::Heavy];

    /// What tells a fighter is of this kind, and how many tubes a hull has for it.
    fn attributes(self, structure: bool) -> (&'static str, &'static str) {
        match (self, structure) {
            (Self::Light, false) => ("fighterSquadronIsLight", "fighterLightSlots"),
            (Self::Light, true) => ("fighterSquadronIsStandupLight", "fighterStandupLightSlots"),
            (Self::Support, false) => ("fighterSquadronIsSupport", "fighterSupportSlots"),
            (Self::Support, true) => ("fighterSquadronIsStandupSupport", "fighterStandupSupportSlots"),
            (Self::Heavy, false) => ("fighterSquadronIsHeavy", "fighterHeavySlots"),
            (Self::Heavy, true) => ("fighterSquadronIsStandupHeavy", "fighterStandupHeavySlots"),
        }
    }
}

/// Where an item goes when fitted.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Placement {
    /// In any slot of a rack.
    Rack(Rack),
    /// In the one slot it is made for.
    Slot(Slot),
    DroneBay,
    FighterBay,
    Cargo,
    /// Into a module.
    Charge,
}

/// Why a fit cannot take an item.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refusal {
    Hull(Placement),
    NoSlot,
    NoModule,
}

impl fmt::Display for Refusal {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Hull(Placement::DroneBay) => "Hull cannot fit this drone type",
            Self::Hull(Placement::FighterBay) => "Hull cannot fit this fighter type",
            Self::Hull(_) => "Hull cannot fit this module type",
            Self::NoSlot => "No free slot for this module type",
            Self::NoModule => "No fitted module can load this charge",
        })
    }
}

/// Which attributes limit what goes where.
pub(crate) struct Restrictions {
    charge_groups: Vec<i32>,
    ship_groups: Vec<i32>,
    ship_types: Vec<i32>,
}

impl Restrictions {
    pub fn new(sde: &esf_data::Sde) -> Self {
        let ids = |names: Vec<String>| names.iter().filter_map(|name| sde.attribute_name_to_id(name)).collect();
        Self {
            charge_groups: ids((1..=5).map(|number| format!("chargeGroup{number}")).collect()),
            ship_groups: ids((1..=20).map(|number| format!("canFitShipGroup{number:02}")).collect()),
            ship_types: ids((1..=12).map(|number| format!("canFitShipType{number}")).collect()),
        }
    }
}

impl Game {
    /// Nothing for what cannot be part of a fit, like a ship.
    pub fn placement(&self, type_id: i32) -> Option<Placement> {
        let found = self.sde.get_type(type_id)?;
        if found.group_id() == SHIP_MODIFIERS {
            return None;
        }
        let number = |name| self.value(type_id, name).map(|value| value as i32);
        Some(match found.category_id() {
            category::SHIP | category::SKILL | category::STRUCTURE => return None,
            category::CHARGE => Placement::Charge,
            category::DRONE => Placement::DroneBay,
            category::FIGHTER => Placement::FighterBay,
            category::SUBSYSTEM => {
                Placement::Slot(Slot::Subsystem((number("subSystemSlot")? - FIRST_SUBSYSTEM_FLAG) as u8))
            }
            category::IMPLANT => number("implantness")
                .map(|index| Slot::Implant(index as u8))
                .or_else(|| number("boosterness").map(|index| Slot::Booster(index as u16)))
                .map_or(Placement::Cargo, Placement::Slot),
            _ => RACK_EFFECTS
                .into_iter()
                .find(|&(effect, _)| self.has_effect(type_id, effect))
                .map_or(Placement::Cargo, |(_, rack)| Placement::Rack(rack)),
        })
    }

    /// The right group, the right size, and room for at least one.
    pub fn accepts_charge(&self, module: i32, charge: i32) -> bool {
        let (Some(into), Some(found)) = (self.sde.get_type(module), self.sde.get_type(charge)) else { return false };
        let size = self.value(module, "chargeSize");
        found.category_id() == category::CHARGE
            && self.values(module, &self.restrictions.charge_groups).any(|group| group == found.group_id())
            && (size.is_none() || size == self.value(charge, "chargeSize"))
            && found.volume().unwrap_or(0.0) <= into.capacity().unwrap_or(0.0)
    }

    pub fn takes_charges(&self, type_id: i32) -> bool {
        self.values(type_id, &self.restrictions.charge_groups).next().is_some()
    }

    pub(crate) fn charges_of(&self, module: i32) -> Vec<i32> {
        let groups: std::collections::BTreeSet<i32> = self.values(module, &self.restrictions.charge_groups).collect();
        let types = groups.into_iter().filter_map(|group| self.group(group)?.type_ids()).flatten();
        types
            .filter(|&charge| {
                self.sde.get_type(charge).is_some_and(|found| found.published()) && self.accepts_charge(module, charge)
            })
            .collect()
    }

    /// Whether a hull takes an item at all, however the rest of the fit looks.
    fn can_fit(&self, type_id: i32, ship: i32) -> bool {
        let (Some(item), Some(hull)) = (self.sde.get_type(type_id), self.sde.get_type(ship)) else { return false };
        let Some(placement) = self.placement(type_id) else { return false };

        let mut restricted = false;
        let mut allowed = false;
        for (attributes, own) in
            [(&self.restrictions.ship_groups, hull.group_id()), (&self.restrictions.ship_types, ship)]
        {
            for value in self.values(type_id, attributes) {
                restricted = true;
                allowed |= value == own;
            }
        }
        if restricted && !allowed {
            return false;
        }
        let rig_size = self.value(type_id, "rigSize");
        if rig_size.is_some() && rig_size != self.value(ship, "rigSize") {
            return false;
        }
        if self.value(type_id, "fitsToShipType").is_some_and(|only| only as i32 != ship) {
            return false;
        }

        let structure = hull.category_id() == category::STRUCTURE;
        match placement {
            Placement::Slot(Slot::Implant(_) | Slot::Booster(_)) => hull.category_id() == category::SHIP,
            Placement::Rack(_) | Placement::Slot(_) => {
                let capital = placement != Placement::Rack(Rack::Rig) && item.volume().unwrap_or(0.0) > CAPITAL_VOLUME;
                (item.category_id() == category::STRUCTURE_MODULE) == structure
                    && (!capital || structure || self.is_set(ship, "isCapitalSize"))
            }
            Placement::FighterBay => self
                .fighter_kind(type_id, structure)
                .is_some_and(|kind| self.is_set(ship, kind.attributes(structure).1)),
            _ => true,
        }
    }

    fn is_set(&self, type_id: i32, attribute: &str) -> bool {
        self.value(type_id, attribute).is_some_and(|value| value != 0.0)
    }

    /// Nothing for what is not a fighter, or not one for a structure or ship.
    fn fighter_kind(&self, type_id: i32, structure: bool) -> Option<FighterKind> {
        FighterKind::ALL.into_iter().find(|kind| self.is_set(type_id, kind.attributes(structure).0))
    }

    /// How many fighters make a full squadron.
    pub(crate) fn squadron_size(&self, type_id: i32) -> u32 {
        self.value(type_id, "fighterSquadronMaxSize").unwrap_or(1.0) as u32
    }
}

impl Simulation {
    /// Whether the hull takes an item and has a slot or bay for it.
    pub fn can_fit(&self, type_id: i32) -> bool {
        let game = self.game();
        game.can_fit(type_id, self.fit().ship.type_id)
            && match game.placement(type_id) {
                Some(Placement::Rack(rack)) => self.slots(rack) > 0,
                Some(Placement::Slot(Slot::Subsystem(_))) => self.slots(Rack::Subsystem) > 0,
                Some(Placement::DroneBay) => self.drone_bay().total > 0.0,
                placement => placement.is_some(),
            }
    }

    /// Why fitting an item where it goes by itself fails.
    pub fn refusal(&self, type_id: i32) -> Option<Refusal> {
        let placement = self.game().placement(type_id)?;
        if !self.can_fit(type_id) {
            return Some(Refusal::Hull(placement));
        }
        match placement {
            Placement::Rack(rack) if self.free_slot(rack).is_none() => Some(Refusal::NoSlot),
            Placement::Charge => {
                let loads = self
                    .fit()
                    .items
                    .iter()
                    .any(|item| !is_bay(item.slot) && self.game().accepts_charge(item.type_id, type_id));
                (!loads).then_some(Refusal::NoModule)
            }
            _ => None,
        }
    }

    pub(crate) fn free_slot(&self, rack: Rack) -> Option<u8> {
        (0..self.slots(rack)).find(|&index| self.item(rack.slot(index)).is_none())
    }

    /// How many more drones of a type can be in space.
    pub(crate) fn drone_room(&self, type_id: i32) -> u32 {
        let ship = |name| self.ship(name).unwrap_or(0.0);
        let by_count = self.character("maxActiveDrones").unwrap_or(0.0) - ship("droneActive");
        let bandwidth = self.game().value(type_id, "droneBandwidthUsed").unwrap_or(0.0);
        let by_bandwidth = if bandwidth > 0.0 {
            ((ship("droneBandwidth") - ship("droneBandwidthLoad")) / bandwidth + 1e-9).floor()
        } else {
            f64::INFINITY
        };
        by_count.min(by_bandwidth).max(0.0) as u32
    }

    /// The squadrons launched of a kind.
    pub fn tubes_of(&self, kind: FighterKind) -> Usage {
        let structure = self.is_structure();
        let launched = self.fit().items.iter().filter(|item| matches!(item.slot, Slot::FighterTube(_)));
        let used = launched.filter(|item| self.game().fighter_kind(item.type_id, structure) == Some(kind)).count();
        Usage { used: used as f64, total: self.ship(kind.attributes(structure).1).unwrap_or(0.0) }
    }

    /// Whether a squadron can be launched from a tube, in place of what is there.
    pub fn tube_takes(&self, type_id: i32, index: u8) -> bool {
        let kind_of = |type_id| self.game().fighter_kind(type_id, self.is_structure());
        let Some(kind) = kind_of(type_id).filter(|_| index < self.tubes()) else { return false };
        let replaced = self.item(Slot::FighterTube(index)).is_some_and(|item| kind_of(item.type_id) == Some(kind));
        let Usage { used, total } = self.tubes_of(kind);
        used - f64::from(u8::from(replaced)) < total
    }

    pub(crate) fn free_tube(&self, type_id: i32) -> Option<u8> {
        (0..self.tubes())
            .find(|&index| self.item(Slot::FighterTube(index)).is_none() && self.tube_takes(type_id, index))
    }
}

pub(crate) fn is_bay(slot: Slot) -> bool {
    matches!(slot, Slot::Cargo | Slot::DroneBay | Slot::FighterBay)
}
