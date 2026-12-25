//! The lines EVE shows in the tooltips of modules, drones and fighters.

mod drone;
mod module;
mod parts;

use crate::Game;

/// A line, or a few under one another. Icons are attributes, by name.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Line {
    /// Rows of text next to one icon.
    Text { icon: &'static str, rows: Vec<String> },
    /// A row of its own without an icon, which says what the next line is.
    Heading(String),
    /// Values in columns of the same width, each with its icon, under an optional title; `icon` leads them.
    Values { title: Option<String>, icon: Option<&'static str>, values: Vec<(&'static str, String)> },
    /// Bonuses next to each other, each with its icon, under a title.
    Bonuses { title: String, bonuses: Vec<(&'static str, String)> },
    /// Text next to EVE's info icon.
    Info(String),
}

impl Game {
    /// Of an attribute by name, to find its icon.
    pub fn attribute_id(&self, name: &str) -> Option<i32> {
        self.sde.attribute_name_to_id(name)
    }
}

impl Line {
    fn new(icon: &'static str, text: String) -> Self {
        Self::Text { icon, rows: vec![text] }
    }
}
