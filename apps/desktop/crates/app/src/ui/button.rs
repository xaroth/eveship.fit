use gpui::{Div, ElementId, SharedString, Stateful, StyleRefinement, div, prelude::*, rgb};

use super::u;
use crate::theme;

/// A button with a text, which does nothing while it is off.
pub fn action(id: impl Into<ElementId>, label: impl Into<SharedString>, on: bool) -> Stateful<Div> {
    frame(id, on).min_w(u(80.0)).px(u(16.0)).child(label.into())
}

/// The same, for other content.
pub fn frame(id: impl Into<ElementId>, on: bool) -> Stateful<Div> {
    div()
        .id(id)
        .flex_none()
        .flex()
        .items_center()
        .justify_center()
        .h(u(32.0))
        .border_1()
        .border_color(rgb(theme::BUTTON_EDGE))
        .bg(rgb(theme::BUTTON))
        .whitespace_nowrap()
        .map(|button| {
            if on {
                let lit = |style: StyleRefinement| {
                    style.bg(rgb(theme::BUTTON_ACTIVE)).border_color(rgb(theme::BUTTON_ACTIVE_EDGE))
                };
                button.hover(lit).tab_index(0).focus_visible(lit)
            } else {
                button.text_color(rgb(theme::MUTED))
            }
        })
}
