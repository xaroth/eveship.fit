//! What the keys reach, and how it looks while they are on it, as the website's `:focus-visible`.

use gpui::{
    App, BoxShadow, ElementId, FocusHandle, InteractiveElement, KeyDownEvent, Modifiers, Styled, Window, px, rgb,
};

use crate::theme;

/// The outline of the website, on the inside so that nothing moves.
pub fn outline<T: Styled>(style: T) -> T {
    let ring = BoxShadow::new(px(0.0), px(0.0), rgb(theme::TEXT).into()).spread_radius(px(1.0)).inset();
    style.shadow(vec![ring])
}

/// Whether this is Enter or Space with Shift, which GPUI does not take for a press, and the website does.
pub fn steps_back(event: &KeyDownEvent) -> bool {
    let stroke = &event.keystroke;
    !event.is_held && matches!(stroke.key.as_str(), "enter" | "space") && stroke.modifiers == Modifiers::shift()
}

pub trait Reach: InteractiveElement + Sized {
    /// A tab stop, outlined while the keys are on it. The element needs an id.
    fn reach(self) -> Self {
        self.tab_index(0).focus_visible(outline)
    }
}

impl<E: InteractiveElement> Reach for E {}

/// A handle to track around other elements, and whether the keys are on one of those.
pub fn keys_within(id: impl Into<ElementId>, window: &mut Window, cx: &mut App) -> (FocusHandle, bool) {
    let handle = window.use_keyed_state(id.into(), cx, |_, cx| cx.focus_handle()).read(cx).clone();
    let within = window.last_input_was_keyboard() && handle.contains_focused(window, cx);
    (handle, within)
}
