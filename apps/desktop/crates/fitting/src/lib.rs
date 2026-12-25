//! Ship fits and what they calculate to, on top of the dogma engine.

pub mod format;
mod game;
mod import;
mod simulation;

pub use esf_dogma_engine::{Fit, State};
pub use game::Game;
pub use import::ImportError;
pub use simulation::{Rack, Simulation, SlotContent, Usage};
