//! Ship fits: what they calculate to, on top of the dogma engine, and how to edit them.

mod browse;
mod edits;
mod export;
pub mod format;
mod game;
mod history;
mod import;
mod rules;
mod simulation;
mod violations;

pub use browse::{Branch, Icon, Key, Node, Tab};
pub use edits::empty_fit;
pub use esf_dogma_engine::{Character, Fit, Slot, State};
pub use game::Game;
pub use history::{History, is_same};
pub use import::ImportError;
pub use rules::{Placement, Refusal};
pub use simulation::{Rack, Simulation, SlotContent, Stack, Usage};
pub use violations::Violations;
