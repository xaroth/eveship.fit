//! What a fit becomes. Each edit gives the new fit, or nothing when it changes nothing.

use esf_dogma_engine::{Charge, Fit, FitItem, Slot, State};

use crate::rules::{Placement, is_bay};
use crate::{Rack, Simulation};

const STATES: [State; 4] = [State::Offline, State::Online, State::Active, State::Overload];

/// A ship without anything on it.
pub fn empty_fit(ship: i32) -> Fit {
    Fit {
        name: None,
        ship: esf_dogma_engine::Ship { type_id: ship, mode: None },
        items: Vec::new(),
        character: Default::default(),
        environment: Default::default(),
        incoming: Default::default(),
    }
}

fn new_item(type_id: i32, slot: Slot, quantity: u32, state: State) -> FitItem {
    FitItem {
        type_id,
        slot,
        quantity,
        state,
        charge: None,
        mutation: None,
        fighter_abilities: None,
        booster_side_effects: Default::default(),
        spool: None,
    }
}

impl Simulation {
    /// Puts an item where EVE would: a module in the first free slot, and a charge in every module that takes it.
    /// With `target`, only there, in place of what is there; the cargo takes anything.
    pub fn with_type(&self, type_id: i32, target: Option<Slot>) -> Option<Fit> {
        let placement = self.game().placement(type_id)?;
        if target == Some(Slot::Cargo) {
            return Some(self.stacked(new_item(type_id, Slot::Cargo, 1, State::Offline)));
        }
        match placement {
            Placement::Rack(rack) => {
                let slot = match target {
                    Some(target) => Some(target).filter(|&slot| Rack::of(slot).is_some_and(|(into, _)| into == rack)),
                    None => self.free_slot(rack).map(|index| rack.slot(index)),
                }?;
                self.with_item(new_item(type_id, slot, 1, State::Active))
            }
            Placement::Slot(slot) => {
                let piloted = !matches!(slot, Slot::Implant(_) | Slot::Booster(_)) || self.is_piloted();
                (piloted && target.is_none_or(|target| target == slot))
                    .then(|| self.with_item(new_item(type_id, slot, 1, State::Active)))?
            }
            Placement::Charge => self.with_charge(type_id, target),
            Placement::DroneBay => target.is_none_or(|target| target == Slot::DroneBay).then(|| {
                let state = if self.drone_room(type_id) > 0 { State::Active } else { State::Offline };
                self.stacked(new_item(type_id, Slot::DroneBay, 1, state))
            }),
            Placement::FighterBay => {
                let size = self.game().squadron_size(type_id);
                if target.is_some_and(|target| target != Slot::FighterBay) {
                    return None;
                }
                let tubes = self.ship("fighterTubes").unwrap_or(0.0) as u8;
                let tube = (0..tubes)
                    .map(Slot::FighterTube)
                    .find(|&tube| self.item(tube).is_none())
                    .filter(|_| target.is_none() && self.tube_takes(type_id));
                Some(match tube {
                    Some(tube) => self.with_item(new_item(type_id, tube, size, State::Active))?,
                    None => self.stacked(new_item(type_id, Slot::FighterBay, size, State::Offline)),
                })
            }
            Placement::Cargo => None,
        }
    }

    fn with_charge(&self, charge: i32, target: Option<Slot>) -> Option<Fit> {
        let mut fit = self.fit().clone();
        let mut changed = false;
        for item in &mut fit.items {
            let loads = !is_bay(item.slot)
                && target.is_none_or(|target| target == item.slot)
                && self.game().accepts_charge(item.type_id, charge);
            if loads && item.charge.as_ref().is_none_or(|loaded| loaded.type_id != charge) {
                item.charge = Some(Charge { type_id: charge });
                changed = true;
            }
        }
        changed.then_some(fit)
    }

    /// In place of what is in its slot; the same type already there stays as it is.
    fn with_item(&self, item: FitItem) -> Option<Fit> {
        let mut fit = self.fit().clone();
        match fit.items.iter_mut().find(|existing| existing.slot == item.slot) {
            Some(existing) if existing.type_id == item.type_id => return None,
            Some(existing) => *existing = item,
            None => fit.items.push(item),
        }
        Some(fit)
    }

    /// Drones, fighters and cargo of the same type and state share a stack.
    fn stacked(&self, item: FitItem) -> Fit {
        let mut fit = self.fit().clone();
        stack(&mut fit, item);
        fit
    }

    fn with_changed(&self, slot: Slot, change: impl FnOnce(&mut FitItem)) -> Option<Fit> {
        let mut fit = self.fit().clone();
        change(fit.items.iter_mut().find(|item| item.slot == slot)?);
        Some(fit)
    }

    /// Moves a module to another slot of its rack, and what is there back; or puts a copy there.
    pub fn with_moved(&self, from: Slot, to: Slot, copy: bool) -> Option<Fit> {
        let (from_rack, _) = Rack::of(from)?;
        let (to_rack, _) = Rack::of(to)?;
        if from == to || from_rack != to_rack || from_rack == Rack::Subsystem {
            return None;
        }
        let mut fit = self.fit().clone();
        let at = fit.items.iter().position(|item| item.slot == from)?;
        let other = fit.items.iter().position(|item| item.slot == to);
        if copy {
            let copied = FitItem { slot: to, ..fit.items[at].clone() };
            match other {
                Some(other) => fit.items[other] = copied,
                None => fit.items.push(copied),
            }
        } else {
            fit.items[at].slot = to;
            if let Some(other) = other {
                fit.items[other].slot = from;
            }
        }
        Some(fit)
    }

    /// The state after its own, going round after the last it can reach; before it with `back`.
    pub fn with_next_state(&self, slot: Slot, back: bool) -> Option<Fit> {
        // A subsystem is always online.
        let content = self.content(slot).filter(|_| !matches!(slot, Slot::Subsystem(_)))?;
        let count = content.max_state as usize + 1;
        let step = if back { count - 1 } else { 1 };
        self.with_changed(slot, |item| item.state = STATES[(content.state as usize + step) % count])
    }

    pub fn with_state(&self, slot: Slot, state: State) -> Option<Fit> {
        self.with_changed(slot, |item| item.state = state)
    }

    pub fn without_charge(&self, slot: Slot) -> Option<Fit> {
        self.with_changed(slot, |item| item.charge = None)
    }

    pub fn without(&self, slot: Slot) -> Option<Fit> {
        self.with_removed(|item| item.slot == slot, false)
    }

    /// Into the cargo, without the charge it holds.
    pub fn with_unfit_to_cargo(&self, slot: Slot) -> Option<Fit> {
        self.with_removed(|item| item.slot == slot, true)
    }

    /// Without its modules, drones and fighters; they go in the cargo with `keep`.
    pub fn with_stripped(&self, keep: bool) -> Option<Fit> {
        let stays = |slot| match slot {
            Slot::Subsystem(_) | Slot::Rig(_) | Slot::Implant(_) | Slot::Booster(_) | Slot::Cargo => true,
            Slot::Service(_) => keep,
            _ => false,
        };
        self.with_removed(|item| !stays(item.slot), keep)
    }

    fn with_removed(&self, which: impl Fn(&FitItem) -> bool, keep: bool) -> Option<Fit> {
        let mut fit = self.fit().clone();
        let removed: Vec<FitItem> = fit.items.extract_if(.., |item| which(item)).collect();
        if removed.is_empty() {
            return None;
        }
        if keep {
            for item in removed {
                stack(&mut fit, FitItem { slot: Slot::Cargo, charge: None, state: State::Offline, ..item });
            }
        }
        Some(fit)
    }

    /// Empties a bay; the fighter bay with its tubes.
    pub fn with_empty_bay(&self, bay: Slot) -> Option<Fit> {
        self.with_removed(|item| in_bay(item.slot, bay), false)
    }

    pub fn without_in_bay(&self, bay: Slot, type_id: i32) -> Option<Fit> {
        self.with_removed(|item| in_bay(item.slot, bay) && item.type_id == type_id, false)
    }

    /// How many of a type are in a bay; of new drones, those there is room for are in space.
    pub fn with_quantity(&self, bay: Slot, type_id: i32, quantity: u32) -> Option<Fit> {
        if bay != Slot::DroneBay {
            return self.with_stacks(bay, type_id, quantity, 0);
        }
        let (total, active) = self.drones(type_id);
        let added = quantity.saturating_sub(total).min(self.drone_room(type_id));
        self.with_stacks(bay, type_id, quantity, (active + added).min(quantity))
    }

    /// How many of the drones of a type are in space.
    pub fn with_active_drones(&self, type_id: i32, active: u32) -> Option<Fit> {
        let (total, _) = self.drones(type_id);
        self.with_stacks(Slot::DroneBay, type_id, total, active.min(total))
    }

    fn drones(&self, type_id: i32) -> (u32, u32) {
        let drones = self.fit().items.iter().filter(|item| item.slot == Slot::DroneBay && item.type_id == type_id);
        drones.fold((0, 0), |(total, active), item| {
            (total + item.quantity, active + if item.state == State::Active { item.quantity } else { 0 })
        })
    }

    /// The stacks of a type become one that is active and one that is not, where the first one was.
    fn with_stacks(&self, bay: Slot, type_id: i32, quantity: u32, active: u32) -> Option<Fit> {
        let mut fit = self.fit().clone();
        let is_it = |item: &FitItem| item.slot == bay && item.type_id == type_id;
        let at = fit.items.iter().position(is_it)?;
        fit.items.retain(|item| !is_it(item));
        let stacks = [(active, State::Active), (quantity - active, State::Offline)];
        let stacks = stacks.into_iter().filter(|(count, _)| *count > 0);
        fit.items.splice(at..at, stacks.map(|(count, state)| new_item(type_id, bay, count, state)));
        Some(fit)
    }

    pub fn with_name(&self, name: &str) -> Fit {
        Fit { name: Some(name.to_owned()).filter(|name| !name.is_empty()), ..self.fit().clone() }
    }

    pub fn with_mode(&self, mode: i32) -> Fit {
        let mut fit = self.fit().clone();
        fit.ship.mode = Some(mode);
        fit
    }
}

fn in_bay(slot: Slot, bay: Slot) -> bool {
    slot == bay || bay == Slot::FighterBay && matches!(slot, Slot::FighterTube(_))
}

fn stack(fit: &mut Fit, item: FitItem) {
    let same = |existing: &&mut FitItem| {
        existing.slot == item.slot
            && existing.type_id == item.type_id
            && existing.state == item.state
            && existing.mutation.is_none()
    };
    match fit.items.iter_mut().find(same).filter(|_| item.mutation.is_none()) {
        Some(existing) => existing.quantity += item.quantity,
        None => fit.items.push(item),
    }
}
