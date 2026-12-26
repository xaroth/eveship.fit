//! The Variations tab: hovering one previews it in place of the fitted one, and double clicking fits it there.

use fitting::{Fit, Info, Place, Simulation};
use gpui::{AnyElement, ClickEvent, Context, FocusHandle, IntoElement, Window, div, prelude::*, rgb};

use super::{Card, ICON, PADDING, Tab, WIDTH, row};
use crate::{
    theme,
    ui::{outline, texture, tip, type_icon, u},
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
    pub(super) fn variation_rows(
        &mut self,
        info: &Info,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Vec<AnyElement> {
        let Some(game) = self.shared.session.read(cx).game().cloned() else { return Vec::new() };
        let mut rows = Vec::new();
        for (group, types) in self.variations.clone() {
            let header = div().flex_none().mt(u(4.0)).px(u(PADDING)).py(u(5.0)).bg(rgb(theme::TREE_HEADER));
            rows.push(header.child(group.clone()).into_any_element());
            for type_id in types {
                let current = type_id == self.asked.type_id;
                let swap = (!current).then(|| self.swap(info, type_id, cx)).flatten();
                let name = game.type_name(type_id).unwrap_or("Unknown").to_owned();
                let label = div()
                    .w(u(LABEL))
                    .flex()
                    .items_center()
                    .gap(u(6.0))
                    .child(type_icon(type_id, 24.0))
                    .child(div().min_w_0().truncate().child(name));
                let focus = swap.map(|_| self.focus_of(type_id, window, cx));
                let label = match swap.zip(focus) {
                    Some((swap, focus)) => {
                        let id = ("variation", type_id as usize);
                        let button = div()
                            .id(id)
                            .track_focus(&focus)
                            .focus_visible(outline)
                            .on_hover(cx.listener(move |this, over, _, cx| this.hover(swap, type_id, *over, cx)))
                            .on_click(cx.listener(move |this, event: &ClickEvent, window, cx| {
                                // Enter fits it; with the pointer it takes a double click.
                                if event.click_count() == 2 || matches!(event, ClickEvent::Keyboard(_)) {
                                    this.activate(swap, type_id, cx);
                                    // What was pressed cannot be pressed again, which would leave the card.
                                    window.focus(&this.focus, cx);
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
                    .tab_index(0)
                    .focus_visible(|style| outline(style).opacity(1.0))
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

    fn swap(&self, info: &Info, type_id: i32, cx: &Context<Self>) -> Option<Swap> {
        let fitting::Subject::Item(at) = self.asked.subject else { return None };
        Swap::of(info, self.shared.session.read(cx).simulation()?, at, type_id)
    }

    /// A tab stop which previews while the keys are on it, as hovering does.
    fn focus_of(&mut self, type_id: i32, window: &mut Window, cx: &mut Context<Self>) -> FocusHandle {
        if let Some((focus, _)) = self.keys.get(&type_id) {
            return focus.clone();
        }
        let focus = cx.focus_handle().tab_index(0).tab_stop(true);
        let over = move |this: &mut Self, over: bool, cx: &mut Context<Self>| {
            let session = this.shared.session.read(cx);
            let Some(game) = session.game() else { return };
            let info = game.info(this.asked.type_id, this.asked.subject, session.simulation());
            if let Some(swap) = this.swap(&info, type_id, cx) {
                this.hover(swap, type_id, over, cx);
            }
        };
        let listeners = [
            cx.on_focus(&focus, window, move |this, window, cx| {
                if window.last_input_was_keyboard() {
                    over(this, true, cx);
                }
            }),
            cx.on_blur(&focus, window, move |this, _, cx| over(this, false, cx)),
        ];
        self.keys.insert(type_id, (focus.clone(), listeners));
        focus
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
