use std::rc::Rc;

use gpui::{
    Anchor, AnyElement, App, Div, ElementId, IntoElement, RenderOnce, ScrollHandle, SharedString, Window, anchored,
    deferred, div, point, prelude::*, px, relative, rgb,
};

use gpui_base::ScrollbarMode;

use super::{scale, scrollbar, u};
use crate::theme;

type Content = Rc<dyn Fn(&mut Window, &mut App) -> AnyElement>;

/// Explains what is in it while the pointer is there.
#[derive(IntoElement)]
pub struct Tip {
    id: ElementId,
    content: Content,
    child: AnyElement,
    list: bool,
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
    Tip { id: id.into(), content: Rc::new(content), child: child.into_any_element(), list: false }
}

/// A `tip_with` for a long list: as wide as its content, and the pointer can go into it to scroll it.
pub fn tip_list(
    id: impl Into<ElementId>,
    content: impl Fn(&mut Window, &mut App) -> AnyElement + 'static,
    child: impl IntoElement,
) -> Tip {
    Tip { list: true, ..tip_with(id, content, child) }
}

impl RenderOnce for Tip {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let state =
            window.use_keyed_state(self.id.clone(), cx, |_, cx| (false, false, cx.focus_handle(), ScrollHandle::new()));
        let (hovered, on_bubble, focus, scroll) = state.read(cx).clone();
        // As on the website, also while the keys are on what it explains.
        let focused = window.last_input_was_keyboard() && focus.contains_focused(window, cx);
        // Both, as leaving one for the other must not close a list.
        let shown = (hovered || on_bubble || focused) && !cx.has_active_drag();
        let bubble = shown.then(|| {
            let unit = scale::window_rem(cx);
            let height = window.viewport_size().height;
            // A list takes what the window has; of the others, only the bonuses of a ship are ever this high.
            let highest =
                if self.list { height - u(60.0).to_pixels(unit) } else { u(500.0).to_pixels(unit).min(height * 0.6) };
            let content = (self.content)(window, cx);
            let content = div()
                .id("tip-scroll")
                .max_h(highest)
                .overflow_y_scroll()
                .track_scroll(&scroll)
                // Clear of the scrollbar.
                .when(self.list, |content| content.pr(u(10.0)))
                .child(content);
            if !self.list {
                return scale::window_sized(cx, framed(content.into_any_element()).max_w(u(320.0))).into_any_element();
            }
            // Always there, to tell that there is more.
            let bar = scrollbar(&scroll, f32::from(unit)).mode(ScrollbarMode::Always);
            let content = div().relative().child(content).child(bar).into_any_element();
            let state = state.clone();
            // The gap to what it explains is part of it, so the pointer can cross.
            let reachable = div().id("tip-list").occlude().child(framed(content)).on_hover(move |over, _, cx| {
                state.update(cx, |(_, on_bubble, ..), cx| {
                    *on_bubble = *over;
                    cx.notify();
                });
            });
            scale::window_sized(cx, reachable).into_any_element()
        });
        let tip = state.clone();
        div()
            .id(self.id)
            .track_focus(&focus)
            // The wheel over its anchor also scrolls it, as the pointer cannot reach most tooltips.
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
