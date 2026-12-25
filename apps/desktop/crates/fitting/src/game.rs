use esf_data::{Error, Names, Sde, eve};
use esf_dogma_engine::Character;

pub(crate) mod category {
    pub const SKILL: i32 = 16;
    pub const STRUCTURE: i32 = 65;
}

/// EVE's static data.
pub struct Game {
    pub(crate) sde: Sde,
    pub(crate) names: Names,
}

impl Game {
    /// From `sde.dat` and `names.dat`, of the same build.
    pub fn new(sde: Vec<u8>, names: Vec<u8>) -> Result<Self, Error> {
        let game = Self { sde: Sde::new(sde)?, names: Names::new(names)? };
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

    pub(crate) fn takes_charges(&self, type_id: i32) -> bool {
        /// `chargeGroup1` to `chargeGroup5`.
        const CHARGE_GROUPS: [i32; 5] = [604, 605, 606, 609, 610];
        self.sde
            .get_type(type_id)
            .and_then(|found: eve::Type<'_>| found.dogma_attributes())
            .is_some_and(|attributes| attributes.iter().any(|one| CHARGE_GROUPS.contains(&one.attribute_id())))
    }
}
