use std::sync::OnceLock;

use esf_data::{Error, Names, Sde, eve};
use esf_dogma_engine::Character;

use crate::{browse::Market, rules::Restrictions};

pub(crate) mod category {
    pub const SHIP: i32 = 6;
    pub const MODULE: i32 = 7;
    pub const CHARGE: i32 = 8;
    pub const SKILL: i32 = 16;
    pub const DRONE: i32 = 18;
    pub const IMPLANT: i32 = 20;
    pub const SUBSYSTEM: i32 = 32;
    pub const STRUCTURE: i32 = 65;
    pub const STRUCTURE_MODULE: i32 = 66;
    pub const FIGHTER: i32 = 87;
}

/// EVE's static data.
pub struct Game {
    pub(crate) sde: Sde,
    pub(crate) names: Names,
    pub(crate) restrictions: Restrictions,
    market: OnceLock<Market>,
}

impl Game {
    /// From `sde.dat` and `names.dat`, of the same build.
    pub fn new(sde: Vec<u8>, names: Vec<u8>) -> Result<Self, Error> {
        let sde = Sde::new(sde)?;
        let restrictions = Restrictions::new(&sde);
        let game = Self { sde, names: Names::new(names)?, restrictions, market: OnceLock::new() };
        esf_data::InfoNameSde::new(&game.sde, Some(&game.names))?;
        Ok(game)
    }

    pub fn type_name(&self, type_id: i32) -> Option<&str> {
        self.sde.get_type(type_id).map(|found| found.name())
    }

    /// A character with every published skill at V.
    pub fn all_skills(&self) -> Character {
        let skills = self
            .sde
            .types()
            .filter(|found| found.category_id() == category::SKILL && found.published())
            .map(|found| (found.id(), 5))
            .collect();
        Character { skills, ..Character::default() }
    }

    /// The modes of a ship, in the order EVE shows them, the one it starts in first.
    pub fn modes(&self, ship: i32) -> Vec<i32> {
        const ORDER: [[&str; 2]; 3] =
            [["Defense", "Primary"], ["Sharpshooter", "Secondary"], ["Propulsion", "Tertiary"]];
        let Some(modes) = self.sde.get_type(ship).and_then(|ship| ship.mode_type_ids()) else { return Vec::new() };
        let mut modes: Vec<i32> = modes.iter().collect();
        modes.sort_by_key(|&mode| {
            let word = self.type_name(mode).and_then(|name| name.strip_suffix(" Mode")?.split(' ').next_back());
            ORDER.iter().position(|words| word.is_some_and(|word| words.contains(&word))).unwrap_or(ORDER.len())
        });
        modes
    }

    pub(crate) fn has_effect(&self, type_id: i32, effect_id: i32) -> bool {
        self.sde
            .get_type(type_id)
            .and_then(|found| found.dogma_effects())
            .is_some_and(|effects| effects.iter().any(|effect| effect.effect_id() == effect_id))
    }

    /// Whether more of an attribute is better; it is for one EVE says nothing about.
    pub fn high_is_good(&self, attribute: &str) -> bool {
        let id = self.sde.attribute_name_to_id(attribute);
        id.and_then(|id| self.sde.get_dogma_attribute(id)).is_none_or(|found| found.high_is_good())
    }

    /// An attribute of a type by name, before any effect applies.
    pub(crate) fn value(&self, type_id: i32, attribute: &str) -> Option<f64> {
        let id = self.sde.attribute_name_to_id(attribute)?;
        let attributes = self.sde.get_type(type_id)?.dogma_attributes()?;
        attributes.iter().find(|one| one.attribute_id() == id).map(|one| f64::from(one.value()))
    }

    /// The values a type has for any of the attributes, which hold IDs.
    pub(crate) fn values(&self, type_id: i32, attributes: &[i32]) -> impl Iterator<Item = i32> {
        let own = self.sde.get_type(type_id).and_then(|found| found.dogma_attributes());
        let own = own.into_iter().flatten();
        own.filter(|one| attributes.contains(&one.attribute_id())).map(|one| one.value() as i32)
    }

    pub(crate) fn volume(&self, type_id: i32) -> f64 {
        self.sde.get_type(type_id).and_then(|found| found.volume()).unwrap_or(0.0).into()
    }

    /// How many charges a full module holds.
    pub fn charges_per_load(&self, module: i32, charge: i32) -> u32 {
        let capacity = self.sde.get_type(module).and_then(|found| found.capacity()).unwrap_or(0.0);
        let volume = self.volume(charge);
        // The slack is for volumes that are not exact as a float.
        if volume > 0.0 { (f64::from(capacity) / volume * (1.0 + 1e-6)) as u32 } else { 0 }
    }

    pub(crate) fn group(&self, id: i32) -> Option<eve::Group<'_>> {
        self.sde.root().groups()?.lookup_by_key(id, |group, id| group.key_compare_with_value(*id))
    }

    pub(crate) fn market(&self) -> &Market {
        self.market.get_or_init(|| Market::new(&self.sde))
    }
}
