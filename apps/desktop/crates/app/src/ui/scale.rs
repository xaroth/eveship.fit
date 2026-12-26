//! The two sizes of EVE's pixels in a window: that of the window, and one for a part of it.

use gpui::{
    AnyElement, App, Bounds, Element, ElementId, Global, GlobalElementId, InspectorElementId, IntoElement, LayoutId,
    Pixels, Window, px,
};

use crate::textures;

#[derive(Default)]
struct Scales {
    window: Pixels,
    /// Pixels of the screen for each of EVE's, which the icons are made for.
    icons: (f32, f32),
}

impl Global for Scales {}

/// To call before anything is laid out. `part` is for what is in a `sized`.
pub fn set_scales(window: &mut Window, cx: &mut App, whole: f32, part: f32) {
    window.set_rem_size(px(whole));
    let icons = (whole * window.scale_factor(), part * window.scale_factor());
    let scales = cx.default_global::<Scales>();
    scales.window = px(whole);
    if std::mem::replace(&mut scales.icons, icons) != icons
        && let Some(textures) = cx.default_global::<textures::Current>().0.clone()
    {
        textures.forget_icons(cx);
    }
}

pub fn window_rem(cx: &App) -> Pixels {
    cx.global::<Scales>().window
}

/// Its child with EVE's pixels `rem` large, also what it defers.
pub struct Rescaled {
    rem: Pixels,
    child: AnyElement,
}

pub fn sized(rem: Pixels, child: impl IntoElement) -> Rescaled {
    Rescaled { rem, child: child.into_any_element() }
}

/// For what is read, like a tooltip, in a part with another size.
pub fn window_sized(cx: &App, child: impl IntoElement) -> Rescaled {
    sized(window_rem(cx), child)
}

impl Element for Rescaled {
    type RequestLayoutState = ();
    type PrepaintState = ();

    fn id(&self) -> Option<ElementId> {
        None
    }

    fn source_location(&self) -> Option<&'static std::panic::Location<'static>> {
        None
    }

    fn request_layout(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> (LayoutId, ()) {
        (window.with_rem_size(Some(self.rem), |window| self.child.request_layout(window, cx)), ())
    }

    fn prepaint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        _: Bounds<Pixels>,
        _: &mut (),
        window: &mut Window,
        cx: &mut App,
    ) {
        window.with_rem_size(Some(self.rem), |window| self.child.prepaint(window, cx));
    }

    fn paint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        _: Bounds<Pixels>,
        _: &mut (),
        _: &mut (),
        window: &mut Window,
        cx: &mut App,
    ) {
        window.with_rem_size(Some(self.rem), |window| self.child.paint(window, cx));
    }
}
