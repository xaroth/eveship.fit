//! The Variations tab: hovering one previews it in place of the fitted one, and double clicking fits it there.

use fitting::{Fit, Info, Place, Simulation};
use gpui::{AnyElement, Context, IntoElement, div, prelude::*, rgb};

use super::{Card, ICON, PADDING, Tab, WIDTH, row};
use crate::{
    theme,
    ui::{texture, tip, type_icon, u},
};

/// Of a row, what is left beside the info button.
const LABEL: f32 = WIDTH - 2.0 * PADDING - 26.0;

/// What a variation does to the fit.
#[derive(Clone, Copy)]
enum Swap {
    Module(usize),
    Charge(usize),
    /// The hull does not take it.
    Refused,
}

impl Swap {
    fn of(info: &Info, current: &Simulation, at: usize, type_id: i32) -> Option<Self> {
        let game = current.game();
        match info.place {
            Place::Loaded(_) => {
                let module = current.fit().items.get(at)?.type_id;
                game.accepts_charge(module, type_id).then_some(Self::Charge(at))
            }
            Place::Fitted(_) if game.placement(type_id).is_some() && !current.can_fit(type_id) => Some(Self::Refused),
            Place::Fitted(_) => Some(Self::Module(at)),
            Place::Hull | Place::NotFitted => None,
        }
    }

    fn change(self, current: &Simulation, type_id: i32) -> Option<Fit> {
        match self {
            Self::Module(at) => current.with_swapped(at, type_id),
            Self::Charge(at) => current.with_type(type_id, Some(current.fit().items.get(at)?.slot)),
            Self::Refused => None,
        }
    }
}

impl Card {
    pub(super) fn variation_rows(&self, info: &Info, cx: &Context<Self>) -> Vec<AnyElement> {
        let session = self.shared.session.read(cx);
        let Some(game) = session.game() else { return Vec::new() };
        let at = match self.asked.subject {
            fitting::Subject::Item(at) => Some(at),
            _ => None,
        };
        let mut rows = Vec::new();
        for (group, types) in &self.variations {
            let header = div().flex_none().mt(u(4.0)).px(u(PADDING)).py(u(5.0)).bg(rgb(theme::TREE_HEADER));
            rows.push(header.child(group.clone()).into_any_element());
            for &type_id in types {
                let current = type_id == self.asked.type_id;
                let swap = session
                    .simulation()
                    .zip(at)
                    .filter(|_| !current)
                    .and_then(|(simulation, at)| Swap::of(info, simulation, at, type_id));
                let name = game.type_name(type_id).unwrap_or("Unknown").to_owned();
                let label = div()
                    .w(u(LABEL))
                    .flex()
                    .items_center()
                    .gap(u(6.0))
                    .child(type_icon(type_id, 24.0))
                    .child(div().min_w_0().truncate().child(name));
                let label = match swap {
                    Some(swap) => {
                        let id = ("variation", type_id as usize);
                        let button = div()
                            .id(id)
                            .on_hover(cx.listener(move |this, over, _, cx| this.hover(swap, type_id, *over, cx)))
                            .on_click(cx.listener(move |this, event: &gpui::ClickEvent, _, cx| {
                                if event.click_count() == 2 {
                                    this.activate(swap, type_id, cx);
                                }
                            }))
                            .child(label);
                        tip(("variation-tip", type_id as usize), "Double click to fit this instead", button)
                            .into_any_element()
                    }
                    None => label.into_any_element(),
                };
                let button = div()
                    .id(("variation-info", type_id as usize))
                    .flex_none()
                    .opacity(0.6)
                    .hover(|style| style.opacity(1.0))
                    .on_click(cx.listener(move |this, _, _, cx| this.look_at(type_id, cx)))
                    .child(texture(ICON, 16.0));
                let background = if current { theme::TAB_ACTIVE } else { theme::BACKGROUND };
                let line = row()
                    .id(("variation-row", type_id as usize))
                    .flex_none()
                    .bg(rgb(background))
                    .when(!current, |line| line.hover(|style| style.bg(rgb(theme::TREE_HOVER))))
                    .child(label)
                    .child(button);
                rows.push(line.into_any_element());
            }
        }
        rows
    }

    fn hover(&mut self, swap: Swap, type_id: i32, over: bool, cx: &mut Context<Self>) {
        // The row the pointer leaves can tell after the one it enters.
        if !over && self.hovered != Some(type_id) {
            return;
        }
        self.hovered = over.then_some(type_id);
        self.shared.session.update(cx, |session, cx| match swap {
            Swap::Refused => session.hold_refusal(over.then_some(type_id), cx),
            _ if over => session.preview(|current| swap.change(current, type_id), cx),
            _ => session.clear_preview(cx),
        });
    }

    fn activate(&mut self, swap: Swap, type_id: i32, cx: &mut Context<Self>) {
        self.hovered = None;
        if matches!(swap, Swap::Refused) {
            self.shared.session.update(cx, |session, cx| session.tell_refusal(type_id, cx));
            return;
        }
        let changes = self.shared.session.read(cx).simulation().and_then(|current| swap.change(current, type_id));
        if changes.is_some() {
            self.about(type_id, cx);
            self.shared.session.update(cx, |session, cx| session.edit(|_| changes, cx));
        }
    }

    /// Of the type on its own, where the card is.
    fn look_at(&mut self, type_id: i32, cx: &mut Context<Self>) {
        self.asked.subject = fitting::Subject::Type;
        self.tab = Tab::Attributes;
        self.hovered = None;
        self.shared.session.update(cx, |session, cx| session.clear_preview(cx));
        self.about(type_id, cx);
    }
}
