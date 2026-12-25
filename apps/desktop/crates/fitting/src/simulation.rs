use std::sync::Arc;

use esf_dogma_engine::{
    Calculation, Character, DamageProfile, Fit, FitItem, ItemResult, Options, Slot, State, calculate,
};

use crate::{Game, game::category};

mod effect {
    pub const LAUNCHER_FITTED: i32 = 40;
    pub const TURRET_FITTED: i32 = 42;
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Rack {
    High,
    Medium,
    Low,
    Rig,
    Subsystem,
    Service,
}

impl Rack {
    pub fn slot(self, index: u8) -> Slot {
        match self {
            Self::High => Slot::High(index),
            Self::Medium => Slot::Medium(index),
            Self::Low => Slot::Low(index),
            Self::Rig => Slot::Rig(index),
            Self::Subsystem => Slot::Subsystem(index),
            Self::Service => Slot::Service(index),
        }
    }

    /// Where a slot is; nothing for one that is not in a rack.
    pub fn of(slot: Slot) -> Option<(Self, u8)> {
        Some(match slot {
            Slot::High(index) => (Self::High, index),
            Slot::Medium(index) => (Self::Medium, index),
            Slot::Low(index) => (Self::Low, index),
            Slot::Rig(index) => (Self::Rig, index),
            Slot::Subsystem(index) => (Self::Subsystem, index),
            Slot::Service(index) => (Self::Service, index),
            _ => return None,
        })
    }

    fn attribute(self) -> &'static str {
        match self {
            Self::High => "hiSlots",
            Self::Medium => "medSlots",
            Self::Low => "lowSlots",
            Self::Rig => "rigSlots",
            Self::Subsystem => "maxSubSystems",
            Self::Service => "serviceSlots",
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Usage {
    pub used: f64,
    pub total: f64,
}

/// What is in a slot, and what it can do.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SlotContent {
    pub type_id: i32,
    pub charge: Option<i32>,
    pub takes_charges: bool,
    pub mutated: bool,
    /// The state reached, which can be lower than the one asked for.
    pub state: State,
    pub max_state: State,
}

/// A row of a bay: everything of one type, the mutated drones of one base type, or another mutated item on its own.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Stack {
    /// Of its first item.
    pub type_id: i32,
    pub quantity: u32,
    /// How many are in space.
    pub active: u32,
    /// The type it was before it was mutated.
    pub mutated_from: Option<i32>,
    /// How many more can be in space.
    pub room: u32,
    /// The place of its first item in the fit.
    pub at: usize,
}

/// The fighters launched from a tube.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Squadron {
    pub type_id: i32,
    pub quantity: u32,
    /// How many make it full.
    pub size: u32,
    /// EVE's number for what it is for.
    pub role: Option<i32>,
}

/// A fit with what it calculates to. An edit makes a new one.
pub struct Simulation {
    game: Arc<Game>,
    /// Without who flies it.
    fit: Fit,
    character: Arc<Character>,
    /// Nothing for what the fit itself says.
    damage_profile: Option<DamageProfile>,
    pub(crate) calculation: Calculation,
}

impl Simulation {
    pub fn new(game: Arc<Game>, fit: Fit, character: Arc<Character>) -> Self {
        Self::under(game, fit, character, None)
    }

    /// With the damage the ship is assumed to take, which is not part of the fit.
    pub fn under(
        game: Arc<Game>,
        mut fit: Fit,
        character: Arc<Character>,
        damage_profile: Option<DamageProfile>,
    ) -> Self {
        let modes = game.modes(fit.ship.type_id);
        if fit.ship.mode.is_none_or(|mode| !modes.contains(&mode)) {
            fit.ship.mode = modes.first().copied();
        }
        fit.character = Character::default();
        let mut flown = Fit { character: Character::clone(&character), ..fit.clone() };
        if let Some(damage_profile) = damage_profile {
            flown.environment.damage_profile = damage_profile;
        }
        let calculation = calculate(&game.sde, &flown, &Options { validate: true, ..Options::default() });
        Self { game, fit, character, damage_profile, calculation }
    }

    /// Another fit, flown by the same character.
    pub fn of(&self, fit: Fit) -> Self {
        Self::under(self.game.clone(), fit, self.character.clone(), self.damage_profile)
    }

    pub fn game(&self) -> &Arc<Game> {
        &self.game
    }

    pub fn fit(&self) -> &Fit {
        &self.fit
    }

    /// The name of the fit, or that of its ship when it has none.
    pub fn title(&self) -> &str {
        let ship = || self.game.type_name(self.fit.ship.type_id).unwrap_or("Unknown");
        self.fit.name.as_deref().filter(|name| !name.is_empty()).unwrap_or_else(ship)
    }

    pub(crate) fn item(&self, slot: Slot) -> Option<&FitItem> {
        self.fit.items.iter().find(|item| item.slot == slot)
    }

    pub fn content(&self, slot: Slot) -> Option<SlotContent> {
        let position = self.fit.items.iter().position(|item| item.slot == slot)?;
        let (item, result) = (&self.fit.items[position], &self.calculation.items[position]);
        Some(SlotContent {
            type_id: item.type_id,
            charge: item.charge.as_ref().map(|charge| charge.type_id),
            takes_charges: self.game.takes_charges(item.type_id),
            mutated: item.mutation.is_some(),
            state: result.state,
            max_state: result.max_state,
        })
    }

    /// How many charges are in a module; nothing for crystals and scripts, which are not used up.
    pub fn charges_in(&self, slot: Slot) -> Option<u32> {
        let position = self.fit.items.iter().position(|item| item.slot == slot)?;
        let charge = self.fit.items[position].charge.as_ref()?.type_id;
        let group = self.game.sde.get_type(charge).and_then(|charge| self.game.group(charge.group_id()));
        if group.is_some_and(|group| group.name().ends_with("Crystal") || group.name().ends_with("Script")) {
            return None;
        }
        self.attribute(&self.calculation.items[position], "chargeAmount").map(|amount| amount as u32)
    }

    /// Fuel blocks an hour the online service modules use.
    pub fn fuel(&self) -> f64 {
        let modules = self.fit.items.iter().zip(&self.calculation.items);
        modules
            .filter(|(item, result)| matches!(item.slot, Slot::Service(_)) && result.state != State::Offline)
            .filter_map(|(_, result)| self.attribute(result, "serviceModuleFuelAmount"))
            .sum()
    }

    pub fn slots(&self, rack: Rack) -> u8 {
        self.ship(rack.attribute()).unwrap_or(0.0) as u8
    }

    /// The boosters by slot, in order.
    pub fn boosters(&self) -> Vec<Slot> {
        let mut slots: Vec<u16> = self
            .fit
            .items
            .iter()
            .filter_map(|item| match item.slot {
                Slot::Booster(index) => Some(index),
                _ => None,
            })
            .collect();
        slots.sort_unstable();
        slots.into_iter().map(Slot::Booster).collect()
    }

    /// The fitted modules that take charges, each type once.
    pub fn charged_modules(&self) -> Vec<i32> {
        let mut modules = Vec::new();
        for item in &self.fit.items {
            let fitted = Rack::of(item.slot).is_some() && self.game.takes_charges(item.type_id);
            if fitted && !modules.contains(&item.type_id) {
                modules.push(item.type_id);
            }
        }
        modules
    }

    /// In m³.
    pub fn cargo(&self) -> Usage {
        self.bay(Slot::Cargo, "capacity")
    }

    pub fn drone_bay(&self) -> Usage {
        self.bay(Slot::DroneBay, "droneCapacity")
    }

    /// Without the squadrons in the tubes.
    pub fn fighter_bay(&self) -> Usage {
        self.bay(Slot::FighterBay, "fighterCapacity")
    }

    fn bay(&self, slot: Slot, capacity: &str) -> Usage {
        let stored = self.fit.items.iter().filter(|item| item.slot == slot);
        let used = stored.map(|item| self.game.volume(item.type_id) * f64::from(item.quantity)).sum();
        Usage { used, total: self.ship(capacity).unwrap_or(0.0) }
    }

    /// How many fighter tubes there are.
    pub fn tubes(&self) -> u8 {
        self.ship("fighterTubes").unwrap_or(0.0) as u8
    }

    pub fn squadron(&self, index: u8) -> Option<Squadron> {
        let item = self.item(Slot::FighterTube(index))?;
        Some(Squadron {
            type_id: item.type_id,
            quantity: item.quantity,
            size: self.game.squadron_size(item.type_id),
            role: self.game.value(item.type_id, "fighterSquadronRole").map(|role| role as i32),
        })
    }

    /// What is in a bay, by name.
    pub fn stacks(&self, bay: Slot) -> Vec<Stack> {
        let mut stacks: Vec<Stack> = Vec::new();
        for (at, item) in self.fit.items.iter().enumerate() {
            if item.slot != bay {
                continue;
            }
            let active = if item.state == State::Active { item.quantity } else { 0 };
            let mutated_from = item.mutation.as_ref().map(|mutation| mutation.base);
            // Mutated drones of one base type share a row; another mutated item has a roll of its own.
            let shares = |stack: &&mut Stack| match mutated_from {
                None => stack.mutated_from.is_none() && stack.type_id == item.type_id,
                Some(_) => bay == Slot::DroneBay && stack.mutated_from == mutated_from,
            };
            match stacks.iter_mut().find(shares) {
                Some(stack) => {
                    stack.quantity += item.quantity;
                    stack.active += active;
                }
                None => stacks.push(Stack {
                    type_id: item.type_id,
                    quantity: item.quantity,
                    active,
                    mutated_from,
                    room: self.drone_room(mutated_from.unwrap_or(item.type_id)),
                    at,
                }),
            }
        }
        stacks.sort_by_key(|stack| {
            let name = self.game.type_name(stack.mutated_from.unwrap_or(stack.type_id)).map(str::to_owned);
            (name, stack.mutated_from.is_some())
        });
        stacks
    }

    /// An attribute of the ship by name, after all effects.
    pub fn ship(&self, attribute: &str) -> Option<f64> {
        self.attribute(&self.calculation.ship, attribute)
    }

    pub fn character(&self, attribute: &str) -> Option<f64> {
        self.attribute(&self.calculation.character, attribute)
    }

    pub fn turrets(&self) -> Usage {
        self.hardpoints(effect::TURRET_FITTED, "turretSlotsLeft")
    }

    pub fn launchers(&self) -> Usage {
        self.hardpoints(effect::LAUNCHER_FITTED, "launcherSlotsLeft")
    }

    pub fn is_structure(&self) -> bool {
        self.game.sde.get_type(self.fit.ship.type_id).is_some_and(|ship| ship.category_id() == category::STRUCTURE)
    }

    /// Flown by a pilot, so it takes implants and boosters.
    pub fn is_piloted(&self) -> bool {
        self.game.sde.get_type(self.fit.ship.type_id).is_none_or(|ship| ship.category_id() == category::SHIP)
    }

    fn hardpoints(&self, effect: i32, total: &str) -> Usage {
        let uses = |item: &&FitItem| matches!(item.slot, Slot::High(_)) && self.game.has_effect(item.type_id, effect);
        let used = self.fit.items.iter().filter(uses).count();
        Usage { used: used as f64, total: self.ship(total).unwrap_or(0.0) }
    }

    fn attribute(&self, result: &ItemResult, name: &str) -> Option<f64> {
        let id = self.game.sde.attribute_name_to_id(name)?;
        result.attributes.get(&id).map(|attribute| attribute.value)
    }
}
