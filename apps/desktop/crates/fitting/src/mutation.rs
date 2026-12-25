//! Mutated modules and drones.

use std::collections::BTreeMap;
use std::hash::{BuildHasher, RandomState};

use esf_dogma_engine::{Fit, FitItem, Mutation, Slot, State};

use crate::{Game, Placement, Rack, Simulation, format::short, rules::is_bay};

/// Dogma units whose values are shown differently from how they are stored.
mod unit {
    pub const METER: i32 = 1;
    pub const MILLISECONDS: i32 = 101;
    pub const INVERSE_ABSOLUTE_PERCENT: i32 = 108;
    pub const MODIFIER_PERCENT: i32 = 109;
    pub const INVERSED_MODIFIER_PERCENT: i32 = 111;
    pub const GROUP_ID: i32 = 115;
    pub const TYPE_ID: i32 = 116;
    pub const SIZE_CLASS: i32 = 117;
    pub const ABSOLUTE_PERCENT: i32 = 127;
    pub const BOOLEAN: i32 = 137;
    pub const LEVEL: i32 = 140;
}

/// What a mutated item was, its mutaplasmid, and the rolled value of each mutated attribute by attribute ID.
#[derive(Clone, Debug, PartialEq)]
pub struct MutationRoll {
    pub base: i32,
    pub mutaplasmid: i32,
    pub attributes: BTreeMap<i32, f64>,
}

/// How far a mutaplasmid can roll an attribute of a type, in the attribute's own values.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MutationRange {
    pub attribute_id: i32,
    /// Before mutation.
    pub base: f64,
    pub min: f64,
    pub max: f64,
    pub high_is_good: bool,
}

impl MutationRange {
    pub fn clamp(&self, value: f64) -> f64 {
        value.clamp(self.min, self.max)
    }

    fn holds(&self, value: f64) -> bool {
        let slack = (self.max - self.min) * 1e-6;
        value >= self.min - slack && value <= self.max + slack
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RollKind {
    Base,
    Worst,
    Best,
    Random,
}

/// The mutated drones of one base type in the drone bay.
#[derive(Clone, Debug, PartialEq)]
pub struct MutatedDrones {
    /// Their places in the items of the fit.
    pub refs: Vec<usize>,
    /// One per drone, the launched ones first.
    pub rolls: Vec<MutationRoll>,
    /// How many of `rolls` are launched.
    pub active: usize,
}

/// The type ID and item ID of an item, from an in-game item link or the two IDs.
pub fn parse_item_link(text: &str) -> Option<(i32, i64)> {
    fn digits(text: &str) -> (&str, &str) {
        text.split_at(text.find(|one: char| !one.is_ascii_digit()).unwrap_or(text.len()))
    }
    let ids = |type_id: &str, item_id: &str| Some((type_id.parse().ok()?, item_id.parse().ok()?));

    let linked = text.match_indices("showinfo:").find_map(|(at, found)| {
        let (type_id, rest) = digits(&text[at + found.len()..]);
        ids(type_id, digits(rest.strip_prefix("//")?).0)
    });
    linked.or_else(|| {
        let (type_id, rest) = digits(text.trim());
        let item_id = rest.trim_start_matches(|one: char| one.is_whitespace() || one == ',' || one == '/');
        ids(type_id, item_id).filter(|_| item_id.len() < rest.len() && digits(item_id).1.is_empty())
    })
}

impl Game {
    /// Whether a module or drone can be mutated.
    pub fn can_mutate(&self, type_id: i32) -> bool {
        let mutated = matches!(
            self.placement(type_id),
            Some(Placement::Rack(Rack::High | Rack::Medium | Rack::Low) | Placement::DroneBay)
        );
        mutated && !self.sde.mutaplasmids_of(type_id).is_empty()
    }

    /// The mutaplasmids that work on a type, the one that rolls least first.
    pub fn mutaplasmids_of(&self, type_id: i32) -> Vec<i32> {
        let width = |mutaplasmid| {
            let ranges = self.mutation_ranges(type_id, mutaplasmid).into_iter();
            ranges
                .map(|range| (range.max - range.min) / if range.base == 0.0 { 1.0 } else { range.base.abs() })
                .sum::<f64>()
        };
        let mut found: Vec<(f64, i32)> =
            self.sde.mutaplasmids_of(type_id).iter().map(|&one| (width(one), one)).collect();
        found.sort_by(|a, b| a.0.total_cmp(&b.0));
        found.into_iter().map(|(_, one)| one).collect()
    }

    /// The type a mutaplasmid turns a type into.
    pub fn mutated_type(&self, base: i32, mutaplasmid: i32) -> Option<i32> {
        let mut mappings = self.sde.get_mutaplasmid(mutaplasmid)?.mappings()?.into_iter();
        let mapping = mappings
            .find(|mapping| mapping.applicable_type_ids().is_some_and(|ids| ids.iter().any(|id| id == base)))?;
        Some(mapping.resulting_type_id())
    }

    /// The attributes a mutaplasmid rolls on a type, in the order of the SDE.
    pub fn mutation_ranges(&self, base: i32, mutaplasmid: i32) -> Vec<MutationRange> {
        let Some(found) = self.sde.get_type(base) else { return Vec::new() };
        let rolled = self.sde.get_mutaplasmid(mutaplasmid).and_then(|plasmid| plasmid.attributes());
        let range = |id: i32, min: f32, max: f32| {
            let own = found.dogma_attributes().into_iter().flatten().find(|one| one.attribute_id() == id);
            let attribute = self.sde.get_dogma_attribute(id);
            let value = own.map(|one| one.value()).or_else(|| attribute.map(|one| one.default_value()))?;
            let ends = [f64::from(value) * f64::from(min), f64::from(value) * f64::from(max)];
            Some(MutationRange {
                attribute_id: id,
                base: value.into(),
                min: ends[0].min(ends[1]),
                max: ends[0].max(ends[1]),
                high_is_good: attribute.is_none_or(|one| one.high_is_good()),
            })
        };
        let rolled = rolled.into_iter().flatten();
        rolled.filter_map(|one| range(one.attribute_id(), one.min(), one.max())).collect()
    }

    /// Whether the mutaplasmid works on the module and can have rolled every value.
    pub fn roll_fits(&self, roll: &MutationRoll) -> bool {
        let ranges = self.mutation_ranges(roll.base, roll.mutaplasmid);
        !ranges.is_empty()
            && ranges
                .iter()
                .all(|range| roll.attributes.get(&range.attribute_id).is_none_or(|&value| range.holds(value)))
    }

    /// Every attribute at its base value, its worst or best end, or rolled at random as EVE does.
    pub fn roll_mutation(&self, base: i32, mutaplasmid: i32, kind: RollKind) -> MutationRoll {
        let random = RandomState::new();
        let roll = |range: MutationRange| {
            let (good, bad) = if range.high_is_good { (range.max, range.min) } else { (range.min, range.max) };
            let value = match kind {
                RollKind::Base => range.base,
                RollKind::Best => good,
                RollKind::Worst => bad,
                RollKind::Random => {
                    let fraction = random.hash_one(range.attribute_id) as f64 / u64::MAX as f64;
                    range.min + fraction * (range.max - range.min)
                }
            };
            (range.attribute_id, value)
        };
        let attributes = self.mutation_ranges(base, mutaplasmid).into_iter().map(roll).collect();
        MutationRoll { base, mutaplasmid, attributes }
    }

    /// The roll of a mutated item, with the narrowest mutaplasmid that covers it.
    pub fn mutation_roll_of(&self, item: &FitItem) -> Option<MutationRoll> {
        let mutation = item.mutation.as_ref()?;
        let mutaplasmids = self.mutaplasmids_into(mutation.base, item.type_id);
        self.narrowest_roll(mutation.base, &mutaplasmids, mutation.attributes.clone())
    }

    fn mutaplasmids_into(&self, base: i32, mutated: i32) -> Vec<i32> {
        let mut found = self.mutaplasmids_of(base);
        found.retain(|&one| self.mutated_type(base, one) == Some(mutated));
        found
    }

    fn narrowest_roll(&self, base: i32, mutaplasmids: &[i32], attributes: BTreeMap<i32, f64>) -> Option<MutationRoll> {
        let mut roll = MutationRoll { base, mutaplasmid: *mutaplasmids.first()?, attributes };
        let fits = |&mutaplasmid: &i32| self.roll_fits(&MutationRoll { mutaplasmid, ..roll.clone() });
        if let Some(found) = mutaplasmids.iter().copied().find(fits) {
            roll.mutaplasmid = found;
        }
        Some(self.complete_roll(&roll))
    }

    /// The drones mutated from `base`, each with the narrowest mutaplasmid that covers its roll.
    pub fn mutated_drones(&self, fit: &Fit, base: i32) -> Option<MutatedDrones> {
        let is_it = |item: &FitItem| {
            item.slot == Slot::DroneBay && item.mutation.as_ref().is_some_and(|mutation| mutation.base == base)
        };
        let refs: Vec<usize> = (0..fit.items.len()).filter(|&at| is_it(&fit.items[at])).collect();
        let mutaplasmids = self.mutaplasmids_into(base, fit.items[*refs.first()?].type_id);

        let (mut drones, idle): (Vec<&FitItem>, Vec<&FitItem>) =
            refs.iter().map(|&at| &fit.items[at]).partition(|item| item.state == State::Active);
        let active = drones.iter().map(|item| item.quantity as usize).sum();
        drones.extend(idle);

        let mut rolls = Vec::new();
        for item in drones {
            let roll = self.narrowest_roll(base, &mutaplasmids, item.mutation.as_ref()?.attributes.clone())?;
            rolls.extend(std::iter::repeat_n(roll, item.quantity as usize));
        }
        Some(MutatedDrones { refs, rolls, active })
    }

    /// The roll on another mutaplasmid, every value as near as that one can roll it.
    pub fn with_mutaplasmid(&self, roll: &MutationRoll, mutaplasmid: i32) -> MutationRoll {
        let near = |range: MutationRange| {
            let value = roll.attributes.get(&range.attribute_id).copied().unwrap_or(range.base);
            (range.attribute_id, range.clamp(value))
        };
        let attributes = self.mutation_ranges(roll.base, mutaplasmid).into_iter().map(near).collect();
        MutationRoll { base: roll.base, mutaplasmid, attributes }
    }

    /// Only the attributes the mutaplasmid rolls; a missing one at its base value.
    fn complete_roll(&self, roll: &MutationRoll) -> MutationRoll {
        let value = |range: MutationRange| {
            (range.attribute_id, roll.attributes.get(&range.attribute_id).copied().unwrap_or(range.base))
        };
        let attributes = self.mutation_ranges(roll.base, roll.mutaplasmid).into_iter().map(value).collect();
        MutationRoll { attributes, ..*roll }
    }

    /// The attribute that says most about a roll: the damage multiplier, or else the first.
    pub fn headline_range(&self, roll: &MutationRoll) -> Option<MutationRange> {
        let damage = self.sde.attribute_name_to_id("damageMultiplier");
        let ranges = self.mutation_ranges(roll.base, roll.mutaplasmid);
        ranges.iter().find(|range| Some(range.attribute_id) == damage).or(ranges.first()).copied()
    }

    /// The name EVE shows for an attribute.
    pub fn attribute_label(&self, id: i32) -> String {
        let found = self.sde.get_dogma_attribute(id);
        let display = found.and_then(|one| one.display_name()).filter(|name| !name.is_empty());
        display.or_else(|| found.map(|one| one.name())).map_or_else(|| id.to_string(), str::to_owned)
    }

    /// An attribute's value the way EVE shows it: converted, rounded, with its unit.
    pub fn format_attribute(&self, id: i32, value: f64) -> String {
        let unit_id = self.sde.get_dogma_attribute(id).map_or(0, |one| one.unit_id());
        let units = self.sde.root().dogma_units();
        let suffix = units.and_then(|units| units.iter().find(|unit| unit.id() == unit_id)?.display_name());
        let number = |shown: f64, suffix: Option<&str>| match suffix.filter(|suffix| !suffix.is_empty()) {
            Some(suffix) => format!("{} {suffix}", short(shown, 2)),
            None => short(shown, 2),
        };
        match unit_id {
            unit::METER if value >= 10_000.0 => number(value / 1000.0, Some("km")),
            unit::METER => number(value, Some("m")),
            unit::MILLISECONDS => number(value / 1000.0, Some("s")),
            unit::INVERSE_ABSOLUTE_PERCENT | unit::INVERSED_MODIFIER_PERCENT => {
                number((1.0 - value) * 100.0, Some("%"))
            }
            unit::MODIFIER_PERCENT => number((value - 1.0) * 100.0, Some("%")),
            unit::ABSOLUTE_PERCENT => number(value * 100.0, Some("%")),
            unit::GROUP_ID => match self.group(value as i32) {
                Some(group) => group.name().to_owned(),
                None => number(value, None),
            },
            unit::TYPE_ID => self.type_name(value as i32).map_or_else(|| number(value, None), str::to_owned),
            unit::SIZE_CLASS => match value as i32 {
                1 => "Small".to_owned(),
                2 => "Medium".to_owned(),
                3 => "Large".to_owned(),
                4 => "X-Large".to_owned(),
                _ => number(value, None),
            },
            unit::BOOLEAN => if value == 0.0 { "No" } else { "Yes" }.to_owned(),
            unit::LEVEL => format!("Level {}", short(value, 2)),
            _ => number(value, suffix),
        }
    }

    /// A roll as Pyfa copies a mutated module or drone.
    pub fn mutation_text(&self, roll: &MutationRoll) -> String {
        let name = |type_id| self.type_name(type_id).map_or_else(|| type_id.to_string(), str::to_owned);
        let values: Vec<String> = roll
            .attributes
            .iter()
            .map(|(&id, &value)| {
                let attribute = self.sde.get_dogma_attribute(id);
                let attribute = attribute.map_or_else(|| id.to_string(), |one| one.name().to_owned());
                let value = format!("{value:.4}");
                format!("{attribute} {}", value.trim_end_matches('0').trim_end_matches('.'))
            })
            .collect();
        format!("{}\n{}\n{}", name(roll.base), name(roll.mutaplasmid), values.join(", "))
    }

    /// A mutated module as Pyfa copies it: its name, the mutaplasmid's, and the rolled values by attribute name.
    pub fn parse_mutation_text(&self, text: &str) -> Option<MutationRoll> {
        let lines: Vec<&str> = text.lines().map(str::trim).filter(|line| !line.is_empty()).collect();
        let (name, mutaplasmid, values) = match lines[..] {
            [name, mutaplasmid] => (name, mutaplasmid, ""),
            [name, mutaplasmid, values] => (name, mutaplasmid, values),
            _ => return None,
        };
        let numbered = name.strip_prefix('[').and_then(|rest| rest.split_once(']'));
        let name = match numbered {
            Some((number, rest)) if !number.is_empty() && number.bytes().all(|byte| byte.is_ascii_digit()) => {
                rest.trim_start()
            }
            _ => name,
        };
        let base = self.sde.type_name_to_id(name)?;
        let mutaplasmid = self.sde.type_name_to_id(mutaplasmid)?;
        self.mutated_type(base, mutaplasmid)?;

        let pair = |pair: &str| {
            let mut words = pair.split_whitespace();
            let (name, value) = (words.next()?, words.next()?);
            let value = value.parse::<f64>().ok().filter(|value| value.is_finite() && words.next().is_none())?;
            Some((self.sde.attribute_name_to_id(name)?, value))
        };
        let attributes = values.split(',').filter_map(pair).collect();
        Some(self.complete_roll(&MutationRoll { base, mutaplasmid, attributes }))
    }
}

/// Items are referred to by their place in the items of the fit.
impl Simulation {
    /// Mutates a module or drone, or with no roll turns it back.
    pub fn with_mutation(&self, at: usize, roll: Option<&MutationRoll>) -> Option<Fit> {
        let mut fit = self.fit().clone();
        self.mutate(fit.items.get_mut(at)?, roll).then_some(fit)
    }

    /// Whether it changed the item.
    fn mutate(&self, item: &mut FitItem, roll: Option<&MutationRoll>) -> bool {
        let Some(roll) = roll else {
            let Some(mutation) = item.mutation.take() else { return false };
            item.type_id = mutation.base;
            return true;
        };
        let game = self.game();
        let base = item.mutation.as_ref().map_or(item.type_id, |mutation| mutation.base);
        let Some(type_id) = game.mutated_type(roll.base, roll.mutaplasmid) else { return false };
        if base != roll.base || !game.can_mutate(base) || game.sde.get_type(type_id).is_none() {
            return false;
        }
        let attributes = game.complete_roll(roll).attributes;
        if item.type_id == type_id && item.mutation.as_ref().is_some_and(|old| old.attributes == attributes) {
            return false;
        }
        item.charge = item.charge.take().filter(|charge| game.accepts_charge(type_id, charge.type_id));
        item.type_id = type_id;
        item.mutation = Some(Mutation { base, attributes });
        true
    }

    /// Fits an item already mutated, a module where its base type would go; also gives where it is.
    pub fn with_mutated(&self, roll: &MutationRoll, target: Option<Slot>) -> Option<(Fit, usize)> {
        match self.game().placement(roll.base)? {
            Placement::DroneBay => self.with_mutated_drone(roll),
            Placement::Rack(rack) => {
                let slot = target.or_else(|| self.free_slot(rack).map(|index| rack.slot(index)))?;
                // Nothing changes when the base type is there already.
                let mut fit = self.with_type(roll.base, Some(slot)).unwrap_or_else(|| self.fit().clone());
                let at = fit.items.iter().position(|item| item.slot == slot && item.type_id == roll.base)?;
                self.mutate(&mut fit.items[at], Some(roll)).then_some((fit, at))
            }
            _ => None,
        }
    }

    fn with_mutated_drone(&self, roll: &MutationRoll) -> Option<(Fit, usize)> {
        let game = self.game();
        let type_id = game.mutated_type(roll.base, roll.mutaplasmid)?;
        if !game.can_mutate(roll.base) || self.drone_bay().total == 0.0 {
            return None;
        }
        let state = if self.drone_room(roll.base) > 0 { State::Active } else { State::Offline };
        let mut fit = self.fit().clone();
        fit.items.push(drone(type_id, state, game.complete_roll(roll)));
        let at = fit.items.len() - 1;
        Some((fit, at))
    }

    /// Mutates one item in the cargo, taking it off its stack, or with no roll turns it back onto the stack of its
    /// type; also gives where it is then. The drone bay has [`Simulation::with_drones_mutation`].
    pub fn with_bay_item_mutation(&self, at: usize, roll: Option<&MutationRoll>) -> Option<(Fit, usize)> {
        let mut fit = self.fit().clone();
        let item = fit.items.get(at).filter(|item| is_bay(item.slot) && item.slot != Slot::DroneBay)?;
        let mut one = item.clone();
        if roll.is_none() {
            if !self.mutate(&mut one, None) {
                return None;
            }
            fit.items.remove(at);
            let stack = fit.items.iter().position(|other| {
                other.slot == one.slot
                    && other.type_id == one.type_id
                    && other.state == one.state
                    && other.mutation.is_none()
            });
            let to = match stack {
                Some(to) => {
                    fit.items[to].quantity += one.quantity;
                    to
                }
                None => {
                    fit.items.push(one);
                    fit.items.len() - 1
                }
            };
            return Some((fit, to));
        }

        let split = one.mutation.is_none() && one.quantity > 1;
        if split {
            one.quantity = 1;
        }
        if !self.mutate(&mut one, roll) {
            return None;
        }
        if split {
            fit.items[at].quantity -= 1;
            fit.items.push(one);
            let to = fit.items.len() - 1;
            Some((fit, to))
        } else {
            fit.items[at] = one;
            Some((fit, at))
        }
    }

    /// Mutates stacks of drones with one roll, or with no roll turns them back.
    pub fn with_drones_mutation(&self, refs: &[usize], roll: Option<&MutationRoll>) -> Option<Fit> {
        let mut fit = self.fit().clone();
        let mut changed = false;
        for &at in refs {
            if let Some(item) = fit.items.get_mut(at) {
                changed |= self.mutate(item, roll);
            }
        }
        changed.then_some(fit)
    }

    /// The roll of each drone mutated from `base`, in the order of [`Game::mutated_drones`].
    pub fn with_mutated_drones(&self, base: i32, rolls: &[MutationRoll]) -> Option<Fit> {
        let drones = self.game().mutated_drones(self.fit(), base)?;
        self.written(&drones, rolls, drones.active)
    }

    /// Of the drones mutated from `base`, launches the first `count`.
    pub fn with_active_mutated_drones(&self, base: i32, count: usize) -> Option<Fit> {
        let drones = self.game().mutated_drones(self.fit(), base)?;
        self.written(&drones, &drones.rolls, count)
    }

    /// How many drones are mutated from `base`; new ones copy the last roll and are launched while there is room.
    pub fn with_mutated_drone_quantity(&self, base: i32, quantity: usize) -> Option<Fit> {
        let drones = self.game().mutated_drones(self.fit(), base)?;
        let (rolls, active) = (&drones.rolls, drones.active);
        if quantity <= rolls.len() {
            return self.written(&drones, &rolls[..quantity], active);
        }
        let added = quantity - rolls.len();
        let launched = added.min(self.drone_room(base) as usize);
        let mut grown = rolls.clone();
        let last = rolls.last()?;
        grown.splice(active..active, std::iter::repeat_n(last.clone(), launched));
        grown.extend(std::iter::repeat_n(last.clone(), added - launched));
        self.written(&drones, &grown, active + launched)
    }

    /// The drones become stacks of the same roll and state, where the first one was.
    fn written(&self, drones: &MutatedDrones, rolls: &[MutationRoll], count: usize) -> Option<Fit> {
        let game = self.game();
        let active = count.min(rolls.len());
        let mut stacks: Vec<FitItem> = Vec::new();
        for (index, roll) in rolls.iter().enumerate() {
            let type_id = game.mutated_type(roll.base, roll.mutaplasmid)?;
            let state = if index < active { State::Active } else { State::Offline };
            let one = drone(type_id, state, game.complete_roll(roll));
            match stacks.last_mut().filter(|last| same_drone(last, &one)) {
                Some(last) => last.quantity += 1,
                None => stacks.push(one),
            }
        }

        let mut fit = self.fit().clone();
        let first = *drones.refs.first()?;
        let type_id = fit.items[first].type_id;
        let unchanged = active == drones.active
            && rolls.len() == drones.rolls.len()
            && stacks.iter().all(|stack| stack.type_id == type_id)
            && rolls.iter().zip(&drones.rolls).all(|(roll, old)| game.complete_roll(roll).attributes == old.attributes);
        if unchanged {
            return None;
        }
        for &at in drones.refs.iter().rev() {
            fit.items.remove(at);
        }
        fit.items.splice(first..first, stacks);
        Some(fit)
    }
}

/// One drone with a complete roll.
fn drone(type_id: i32, state: State, roll: MutationRoll) -> FitItem {
    FitItem {
        type_id,
        slot: Slot::DroneBay,
        quantity: 1,
        state,
        charge: None,
        mutation: Some(Mutation { base: roll.base, attributes: roll.attributes }),
        fighter_abilities: None,
        booster_side_effects: Default::default(),
        spool: None,
    }
}

fn same_drone(a: &FitItem, b: &FitItem) -> bool {
    let roll = |item: &FitItem| item.mutation.as_ref().map(|mutation| mutation.attributes.clone());
    a.type_id == b.type_id && a.state == b.state && roll(a) == roll(b)
}
