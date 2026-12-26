//! Where an element is, and a card next to it, as the website anchors them.

use std::{cell::Cell, rc::Rc};

use gpui::{
    AnyElement, App, Bounds, Element, ElementId, GlobalElementId, InspectorElementId, IntoElement, LayoutId, Pixels,
    Position, Style, Window, canvas, point, prelude::*, px,
};

/// Where an element was last drawn.
pub type Place = Rc<Cell<Bounds<Pixels>>>;

/// A child that records in `place` where its parent is.
pub fn measure(place: &Place) -> impl IntoElement {
    let place = place.clone();
    canvas(move |bounds, _, _| place.set(bounds), |_, (), _, _| {}).absolute().top_0().left_0().size_full()
}

/// Its child beside `anchor`, with their tops level, `gap` apart. Where that does not fit it goes to the other side,
/// or up to where their bottoms are level.
pub struct Beside {
    anchor: Bounds<Pixels>,
    left: bool,
    gap: Pixels,
    child: AnyElement,
}

pub fn beside(anchor: Bounds<Pixels>, left: bool, gap: Pixels, child: impl IntoElement) -> Beside {
    Beside { anchor, left, gap, child: child.into_any_element() }
}

impl Element for Beside {
    type RequestLayoutState = LayoutId;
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
    ) -> (LayoutId, LayoutId) {
        let child = self.child.request_layout(window, cx);
        let style = Style { position: Position::Absolute, ..Style::default() };
        (window.request_layout(style, [child], cx), child)
    }

    fn prepaint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        child: &mut LayoutId,
        window: &mut Window,
        cx: &mut App,
    ) {
        let size = window.layout_bounds(*child).size;
        let (viewport, anchor) = (window.viewport_size(), self.anchor);
        let left_of = anchor.left() - self.gap - size.width;
        let right_of = anchor.right() + self.gap;
        let fits = |x: Pixels| x >= px(0.0) && x + size.width <= viewport.width;
        let (first, other) = if self.left { (left_of, right_of) } else { (right_of, left_of) };
        let x = if fits(first) || !fits(other) { first } else { other };
        let above = anchor.bottom() - size.height;
        let fits_below = anchor.top() + size.height <= viewport.height;
        let y = if fits_below || above < px(0.0) { anchor.top() } else { above };
        let x = x.min(viewport.width - size.width).max(px(0.0));
        let y = y.min(viewport.height - size.height).max(px(0.0));
        let offset = point(x, y) - bounds.origin;
        window.with_element_offset(offset, |window| self.child.prepaint(window, cx));
    }

    fn paint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        _: Bounds<Pixels>,
        _: &mut LayoutId,
        _: &mut (),
        window: &mut Window,
        cx: &mut App,
    ) {
        self.child.paint(window, cx);
    }
}
