//! What every layout is built from, in the style of the website.

mod anchor;
mod button;
pub mod dialog;
mod focus;
mod icon;
pub mod overlays;
mod scale;
mod tip;

use gpui::{Rems, ScrollHandle, px, rems, rgb};
use gpui_base::Scrollbar;

use crate::theme;

pub use anchor::{Place, beside, measure};
pub use button::{action, frame};
pub use focus::{Reach, keys_within, outline, steps_back};
pub use icon::{icon, texture, type_icon};
pub use overlays::{Entry, Overlays};
pub use scale::{set_scales, sized, window_sized};
pub use tip::{bubble, tip, tip_wide, tip_with};

/// EVE's pixels, which are as large as the window makes them.
pub fn u(units: f32) -> Rems {
    rems(units)
}

/// The thin scrollbar of a list; `unit` is how large EVE's pixels are.
pub fn scrollbar(scroll: &ScrollHandle, unit: f32) -> Scrollbar {
    Scrollbar::vertical(scroll).styles(|styles| {
        let (thumb, clear) = (gpui::Hsla::from(rgb(theme::BORDER)), gpui::transparent_black());
        styles
            .thumb(|style| style.bg(thumb).width(px(6.0 * unit)))
            .thumb_hover(|style| style.bg(thumb).width(px(6.0 * unit)))
            .thumb_active(|style| style.bg(thumb).width(px(6.0 * unit)))
            .track(|style| style.bg(clear).border_color(clear).width(px(8.0 * unit)))
            .track_hover(|style| style.bg(clear).border_color(clear).width(px(8.0 * unit)))
            .track_active(|style| style.bg(clear).border_color(clear).width(px(8.0 * unit)))
    })
}
