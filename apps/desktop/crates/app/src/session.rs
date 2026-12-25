use std::sync::Arc;

use fitting::{Game, Rack, Simulation};
use gpui::{Context, SharedString};

const EXAMPLE: &str = include_str!("../../fitting/tests/rifter.eft");

/// The fit that is open, which every view shows.
pub struct Session {
    game: Arc<Game>,
    simulation: Option<Simulation>,
    /// Why the fit last pasted was not opened.
    error: Option<SharedString>,
}

impl Session {
    pub fn new(game: Arc<Game>) -> Self {
        Self { game, simulation: None, error: None }
    }

    pub fn simulation(&self) -> Option<&Simulation> {
        self.simulation.as_ref()
    }

    pub fn error(&self) -> Option<SharedString> {
        self.error.clone()
    }

    /// Opens a fit in any format; keeps the one that is open when it cannot be read.
    pub fn open(&mut self, text: &str, cx: &mut Context<Self>) {
        match self.game.import(text, self.game.all_skills()) {
            Ok(fit) => {
                self.simulation = Some(Simulation::new(self.game.clone(), fit));
                self.error = None;
            }
            Err(error) => self.error = Some(error.to_string().into()),
        }
        cx.notify();
    }

    pub fn open_example(&mut self, cx: &mut Context<Self>) {
        self.open(EXAMPLE, cx);
    }

    pub fn cycle_state(&mut self, rack: Rack, index: u8, back: bool, cx: &mut Context<Self>) {
        if let Some(simulation) = &mut self.simulation {
            simulation.cycle_state(rack, index, back);
            cx.notify();
        }
    }

    pub fn set_mode(&mut self, mode: i32, cx: &mut Context<Self>) {
        if let Some(simulation) = &mut self.simulation {
            simulation.set_mode(mode);
            cx.notify();
        }
    }
}
