use std::rc::Rc;

use gpui::{
    Anchor, AnyElement, App, Div, ElementId, IntoElement, RenderOnce, ScrollHandle, SharedString, Window, anchored,
    deferred, div, point, prelude::*, px, relative, rgb,
};

use super::{scale, u};
use crate::theme;

type Content = Rc<dyn Fn(&mut Window, &mut App) -> AnyElement>;

/// Explains what is in it while the pointer is there.
#[derive(IntoElement)]
pub struct Tip {
    id: ElementId,
    content: Content,
    child: AnyElement,
    wide: bool,
}

pub fn tip(id: impl Into<ElementId>, label: impl Into<SharedString>, child: impl IntoElement) -> Tip {
    let label = label.into();
    tip_with(id, move |_, _| div().child(label.clone()).into_any_element(), child)
}

pub fn tip_with(
    id: impl Into<ElementId>,
    content: impl Fn(&mut Window, &mut App) -> AnyElement + 'static,
    child: impl IntoElement,
) -> Tip {
    Tip { id: id.into(), content: Rc::new(content), child: child.into_any_element(), wide: false }
}

/// A `tip_with` as wide as its content.
pub fn tip_wide(
    id: impl Into<ElementId>,
    content: impl Fn(&mut Window, &mut App) -> AnyElement + 'static,
    child: impl IntoElement,
) -> Tip {
    Tip { wide: true, ..tip_with(id, content, child) }
}

impl RenderOnce for Tip {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let state =
            window.use_keyed_state(self.id.clone(), cx, |_, cx| (false, cx.focus_handle(), ScrollHandle::new()));
        let (hovered, focus, scroll) = state.read(cx).clone();
        // As on the website, also while the keys are on what it explains.
        let focused = window.last_input_was_keyboard() && focus.contains_focused(window, cx);
        let shown = (hovered || focused) && !cx.has_active_drag();
        let bubble = shown.then(|| {
            // Only the bonuses of a ship are ever higher than this.
            let highest = u(500.0).to_pixels(scale::window_rem(cx)).min(window.viewport_size().height * 0.6);
            let content = (self.content)(window, cx);
            let content =
                div().id("tip-scroll").max_h(highest).overflow_y_scroll().track_scroll(&scroll).child(content);
            let content = content.into_any_element();
            let framed = if self.wide { framed(content) } else { framed(content).max_w(u(320.0)) };
            scale::window_sized(cx, framed)
        });
        let tip = state.clone();
        div()
            .id(self.id)
            .track_focus(&focus)
            // The pointer cannot reach the tooltip, so the wheel over its anchor scrolls it.
            .on_scroll(move |event, window, cx| {
                let (offset, most) = (scroll.offset(), scroll.max_offset().y);
                let to = (offset.y + event.delta.pixel_delta(window.line_height()).y).clamp(-most, px(0.0));
                if shown && to != offset.y {
                    scroll.set_offset(point(offset.x, to));
                    cx.stop_propagation();
                    tip.update(cx, |_, cx| cx.notify());
                }
            })
            .relative()
            .flex_none()
            .on_hover(move |over, _, cx| {
                state.update(cx, |(hovered, ..), cx| {
                    *hovered = *over;
                    cx.notify();
                });
            })
            .child(self.child)
            .children(bubble.map(|bubble| {
                div().absolute().top_0().left(relative(0.5)).child(
                    deferred(anchored().anchor(Anchor::BottomCenter).snap_to_window_with_margin(px(4.0)).child(bubble))
                        .with_priority(4),
                )
            }))
    }
}

pub fn bubble(content: AnyElement, cx: &App) -> impl IntoElement + use<> {
    scale::window_sized(cx, framed(content).max_w(u(320.0)))
}

fn framed(content: AnyElement) -> Div {
    div().pb(u(8.0)).child(
        div()
            .px(u(14.0))
            .py(u(8.0))
            .border_1()
            .border_color(rgb(theme::BORDER))
            .bg(theme::alpha(theme::BACKGROUND, 0.95))
            .text_color(rgb(theme::TEXT))
            .child(content),
    )
}
