//! Ship fits: what they calculate to, on top of the dogma engine, and how to edit them.

mod browse;
mod edits;
mod export;
pub mod format;
mod game;
mod history;
mod import;
mod info;
mod lines;
mod mutation;
mod rules;
mod simulation;
mod texts;
mod violations;

pub use browse::{Branch, Icon, Key, Node, Tab};
pub use edits::empty_fit;
pub use esf_dogma_engine::{Character, DamageProfile, Fit, Slot, State};
pub use game::Game;
pub use history::{History, is_same};
pub use import::ImportError;
pub use info::{Info, InfoAttribute, Place, Subject};
pub use lines::Line;
pub use mutation::{MutatedDrones, MutationRange, MutationRoll, RollKind, parse_item_link};
pub use rules::{FighterKind, Placement, Refusal};
pub use simulation::{Rack, Simulation, SlotContent, Squadron, Stack, Usage};
pub use texts::{Bonus, BonusSection, Span, Texts};
pub use violations::Violations;
