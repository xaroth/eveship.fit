use std::sync::Arc;

use esf_dogma_engine::{Calculation, Fit, FitItem, ItemResult, Options, Slot, State, calculate};

use crate::{Game, game::category};

mod effect {
    pub const LAUNCHER_FITTED: i32 = 40;
    pub const TURRET_FITTED: i32 = 42;
}

const STATES: [State; 4] = [State::Offline, State::Online, State::Active, State::Overload];

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Rack {
    High,
    Medium,
    Low,
    Rig,
    Subsystem,
}

impl Rack {
    fn slot(self, index: u8) -> Slot {
        match self {
            Self::High => Slot::High(index),
            Self::Medium => Slot::Medium(index),
            Self::Low => Slot::Low(index),
            Self::Rig => Slot::Rig(index),
            Self::Subsystem => Slot::Subsystem(index),
        }
    }

    fn attribute(self) -> &'static str {
        match self {
            Self::High => "hiSlots",
            Self::Medium => "medSlots",
            Self::Low => "lowSlots",
            Self::Rig => "rigSlots",
            Self::Subsystem => "maxSubSystems",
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

/// A fit that recalculates when it changes.
pub struct Simulation {
    game: Arc<Game>,
    fit: Fit,
    calculation: Calculation,
}

impl Simulation {
    pub fn new(game: Arc<Game>, mut fit: Fit) -> Self {
        if fit.ship.mode.is_none() {
            fit.ship.mode = game.modes(fit.ship.type_id).first().copied();
        }
        let calculation = run(&game, &fit);
        Self { game, fit, calculation }
    }

    pub fn game(&self) -> &Game {
        &self.game
    }

    pub fn fit(&self) -> &Fit {
        &self.fit
    }

    pub fn slot(&self, rack: Rack, index: u8) -> Option<SlotContent> {
        let position = self.position(rack, index)?;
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

    pub fn slots(&self, rack: Rack) -> u8 {
        self.ship(rack.attribute()).unwrap_or(0.0) as u8
    }

    /// Puts a module in the state after its own, going round after the last it can reach; before it with `back`.
    pub fn cycle_state(&mut self, rack: Rack, index: u8, back: bool) {
        // A subsystem is always online.
        let Some(position) = self.position(rack, index).filter(|_| rack != Rack::Subsystem) else { return };
        let result = &self.calculation.items[position];
        let count = result.max_state as usize + 1;
        let step = if back { count - 1 } else { 1 };
        self.fit.items[position].state = STATES[(result.state as usize + step) % count];
        self.recalculate();
    }

    pub fn set_mode(&mut self, mode: i32) {
        self.fit.ship.mode = Some(mode);
        self.recalculate();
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

    /// How many of EVE's fitting rules the fit breaks.
    pub fn violations(&self) -> usize {
        self.calculation.violations.as_ref().map_or(0, Vec::len)
    }

    fn position(&self, rack: Rack, index: u8) -> Option<usize> {
        let slot = rack.slot(index);
        self.fit.items.iter().position(|item| item.slot == slot)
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

    fn recalculate(&mut self) {
        self.calculation = run(&self.game, &self.fit);
    }
}

fn run(game: &Game, fit: &Fit) -> Calculation {
    calculate(&game.sde, fit, &Options { validate: true, ..Options::default() })
}
