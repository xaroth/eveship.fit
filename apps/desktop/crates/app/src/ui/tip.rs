use std::rc::Rc;

use gpui::{
    Anchor, AnyElement, App, Div, ElementId, IntoElement, RenderOnce, SharedString, Window, anchored, deferred, div,
    prelude::*, px, relative, rgb,
};

use super::u;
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
        let hovered = window.use_keyed_state(self.id.clone(), cx, |_, _| false);
        let shown = *hovered.read(cx) && !cx.has_active_drag();
        let bubble = shown.then(|| {
            let content = (self.content)(window, cx);
            if self.wide { framed(content) } else { framed(content).max_w(u(320.0)) }
        });
        div()
            .id(self.id)
            .relative()
            .flex_none()
            .on_hover(move |over, _, cx| {
                hovered.update(cx, |hovered, cx| {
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

pub fn bubble(content: AnyElement) -> impl IntoElement {
    framed(content).max_w(u(320.0))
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
