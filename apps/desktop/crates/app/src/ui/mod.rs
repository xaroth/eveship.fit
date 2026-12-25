//! What every layout is built from, in the style of the website.

mod button;
pub mod dialog;
mod icon;
pub mod overlays;
mod tip;

use gpui::{Rems, rems};

pub use button::{action, frame};
pub use icon::{icon, texture, type_icon};
pub use overlays::{Entry, Overlays};
pub use tip::{bubble, tip, tip_with};

/// EVE's pixels, which are as large as the window makes them.
pub fn u(units: f32) -> Rems {
    rems(units)
}
