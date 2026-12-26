//! The window to roll a mutation in, next to what asked for it, as the website has it.

mod attributes;
mod import;
mod picker;

use std::{cell::Cell, collections::BTreeSet, rc::Rc};

use fitting::{Fit, Game, MutatedDrones, MutationRoll, Simulation, Slot};
use gpui::{
    Bounds, Context, Div, EventEmitter, FocusHandle, IntoElement, MouseDownEvent, Pixels, Render, SharedString, Window,
    canvas, deferred, div, prelude::*, relative, rgb,
};
use gpui_base::{input::TextareaState, slider::SliderState};

use crate::{
    layout::Shared,
    root::{Close, FocusNext, FocusPrevious},
    session::{Mutate, Mutating},
    theme,
    ui::{Reach, beside, outline, texture, type_icon, u},
};

/// Of the card, in EVE's pixels.
const WIDTH: f32 = 460.0;
const BORDER: f32 = 1.0;
const PADDING: f32 = 12.0;
/// Between the card and what it is beside.
const GAP: f32 = 8.0;
/// What is left of the width for what is in it.
const INNER: f32 = WIDTH - 2.0 * (BORDER + PADDING);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Tab {
    Attributes,
    Import,
}

/// A value the slider is being moved to.
#[derive(Clone, Copy)]
struct Sliding {
    attribute: i32,
    value: f64,
    mutaplasmid: i32,
}

/// What the card is about, as the fit has it.
struct Shown {
    /// The type after mutation.
    type_id: i32,
    fitted: MutationRoll,
    /// With the mutaplasmid picked here, and what the slider is at.
    roll: MutationRoll,
    drones: Option<MutatedDrones>,
}

struct Slide {
    attribute: i32,
    range: (f32, f32),
    state: gpui::Entity<SliderState>,
    /// For the keys.
    focus: FocusHandle,
    _events: gpui::Subscription,
    _blur: gpui::Subscription,
}

pub struct Card {
    shared: Shared,
    asked: Mutate,
    tab: Tab,
    /// Picked here, as a roll can fit several.
    chosen: Option<i32>,
    sliding: Option<Sliding>,
    /// The drones of the row that changes leave alone.
    unselected: BTreeSet<usize>,
    sliders: Vec<Slide>,
    /// The mutaplasmid pointed at, while their list is open.
    picking: Option<i32>,
    list: Rc<Cell<Bounds<Pixels>>>,
    text: Option<(gpui::Entity<TextareaState>, gpui::Subscription)>,
    error: Option<SharedString>,
    focus: FocusHandle,
    /// Gets the focus back.
    before: Option<FocusHandle>,
}

/// The card is done.
pub struct Closed;

impl EventEmitter<Closed> for Card {}

impl Card {
    pub fn new(shared: Shared, asked: Mutate, window: &mut Window, cx: &mut Context<Self>) -> Self {
        cx.observe(&shared.session, |this, session, cx| {
            let gone = session.read(cx).simulation().is_none_or(|current| this.shown(current).is_none());
            if gone {
                cx.emit(Closed);
            }
            cx.notify();
        })
        .detach();
        let before = window.focused(cx);
        let focus = cx.focus_handle();
        focus.focus(window, cx);
        Self {
            shared,
            asked,
            tab: Tab::Attributes,
            chosen: None,
            sliding: None,
            unselected: BTreeSet::new(),
            sliders: Vec::new(),
            picking: None,
            list: Rc::default(),
            text: None,
            error: None,
            focus,
            before,
        }
    }

    /// Takes back what only showed while it was open.
    pub fn close(&self, window: &mut Window, cx: &mut Context<Self>) {
        self.shared.session.update(cx, |session, cx| {
            session.popup = Bounds::default();
            session.clear_preview(cx);
        });
        if let Some(before) = &self.before {
            window.focus(before, cx);
        }
    }

    /// Where the module is: in its slot, or in the cargo the item it was opened for, while that is still mutated from
    /// the same type; as items move up when others go, it may not be.
    fn locate(&self, fit: &Fit) -> Option<usize> {
        match self.asked.target {
            Mutating::Slot(slot) => fit.items.iter().position(|item| item.slot == slot),
            Mutating::Cargo { at, base } => fit.items.get(at).and_then(|item| {
                let same = item.mutation.as_ref().is_some_and(|mutation| mutation.base == base);
                (item.slot == Slot::Cargo && same).then_some(at)
            }),
            Mutating::Drones(_) => None,
        }
    }

    /// The drones of a row that changes go for; all when none are.
    fn selected(&self, count: usize) -> Vec<usize> {
        let picked: Vec<usize> = (0..count).filter(|index| !self.unselected.contains(index)).collect();
        if picked.is_empty() { (0..count).collect() } else { picked }
    }

    /// A click on a drone picks only that one, and again all; with `adding`, it adds or removes it.
    fn select(&mut self, index: usize, count: usize, adding: bool) {
        let selected = self.selected(count);
        let only = selected == [index];
        if !adding {
            self.unselected = (0..count).filter(|&other| !only && other != index).collect();
        } else if !only {
            self.unselected = (0..count).filter(|&other| selected.contains(&other) == (other == index)).collect();
        }
    }

    fn shown(&self, simulation: &Simulation) -> Option<Shown> {
        let (game, fit) = (simulation.game(), simulation.fit());
        let (type_id, fitted, drones) = match self.asked.target {
            Mutating::Drones(base) => {
                let drones = game.mutated_drones(fit, base)?;
                let first = *self.selected(drones.rolls.len()).first()?;
                (fit.items[*drones.refs.first()?].type_id, drones.rolls.get(first)?.clone(), Some(drones))
            }
            _ => {
                let item = &fit.items[self.locate(fit)?];
                (item.type_id, game.mutation_roll_of(item)?, None)
            }
        };
        let fits = |&mutaplasmid: &i32| game.roll_fits(&MutationRoll { mutaplasmid, ..fitted.clone() });
        let mutaplasmid = self.chosen.filter(fits).unwrap_or(fitted.mutaplasmid);
        let mut roll = MutationRoll { mutaplasmid, ..fitted.clone() };
        if let Some(sliding) = self.sliding {
            roll.mutaplasmid = sliding.mutaplasmid;
            roll.attributes.insert(sliding.attribute, sliding.value);
        }
        Some(Shown { type_id, fitted, roll, drones })
    }

    /// The fit with the roll changed, for every selected drone on its own.
    fn changed(&self, current: &Simulation, change: &dyn Fn(&Game, &MutationRoll) -> MutationRoll) -> Option<Fit> {
        let game = current.game();
        match self.asked.target {
            Mutating::Drones(base) => {
                let mut rolls = game.mutated_drones(current.fit(), base)?.rolls;
                for index in self.selected(rolls.len()) {
                    rolls[index] = change(game, &rolls[index]);
                }
                current.with_mutated_drones(base, &rolls)
            }
            _ => {
                let at = self.locate(current.fit())?;
                let before = game.mutation_roll_of(&current.fit().items[at])?;
                current.with_mutation(at, Some(&change(game, &before)))
            }
        }
    }

    /// One entry in the history.
    fn commit(
        &mut self,
        mutaplasmid: i32,
        change: impl Fn(&Game, &MutationRoll) -> MutationRoll,
        cx: &mut Context<Self>,
    ) {
        self.sliding = None;
        self.chosen = Some(mutaplasmid);
        self.shared.session.clone().update(cx, |session, cx| {
            session.clear_preview(cx);
            session.edit(|current| self.changed(current, &change), cx);
        });
        cx.notify();
    }

    fn header(&self, simulation: &Simulation, shown: &Shown) -> Div {
        let game = simulation.game();
        let name = |type_id| game.type_name(type_id).unwrap_or("Unknown").to_owned();
        let place = match self.asked.target {
            Mutating::Slot(slot) => format!("Fitted · {}", slot_name(slot)),
            Mutating::Drones(_) => format!("Fitted · {}", slot_name(Slot::DroneBay)),
            Mutating::Cargo { .. } => format!("In {}", slot_name(Slot::Cargo)),
        };
        let title = div()
            .min_w_0()
            .flex()
            .flex_col()
            .gap(u(2.0))
            .child(format!("Mutate {}", name(shown.roll.base)))
            .child(div().text_color(rgb(theme::MUTED)).child(name(shown.roll.mutaplasmid)))
            .child(place);
        div().flex().items_center().gap(u(10.0)).pr(u(16.0)).child(type_icon(shown.type_id, 64.0)).child(title)
    }

    fn tabs(&self, cx: &Context<Self>) -> Div {
        let tab = |id: &'static str, label: &'static str, tab: Tab| {
            let selected = self.tab == tab;
            div()
                .id(id)
                .reach()
                .relative()
                .pt(u(4.0))
                .pb(u(6.0))
                .text_color(rgb(if selected { theme::TEXT } else { theme::MUTED }))
                .on_click(cx.listener(move |this, _, window, cx| this.show(tab, window, cx)))
                .child(label)
                .when(selected, |tab| {
                    let line = div().absolute().left_0().bottom_0().w_full().h(u(2.0));
                    tab.child(line.bg(rgb(theme::BUTTON_ACTIVE_EDGE)))
                })
        };
        div()
            .flex()
            .gap(u(16.0))
            .mt(u(8.0))
            .border_b_1()
            .border_color(rgb(theme::INPUT_BORDER))
            .child(tab("mutate-attributes", "Attributes", Tab::Attributes))
            .child(tab("mutate-import", "Import", Tab::Import))
    }

    fn escape(&mut self, cx: &mut Context<Self>) {
        if self.picking.take().is_some() {
            cx.notify();
        } else if self.shared.overlays.read(cx).is_open() {
            cx.propagate();
        } else {
            cx.emit(Closed);
        }
    }

    fn close_picker(&mut self, cx: &mut Context<Self>) {
        if self.picking.take().is_some() {
            cx.notify();
        } else {
            cx.propagate();
        }
    }

    fn outside(&mut self, event: &MouseDownEvent, cx: &mut Context<Self>) {
        let in_list = self.picking.is_some() && self.list.get().contains(&event.position);
        if !in_list && !self.shared.overlays.read(cx).is_open() {
            cx.emit(Closed);
        }
    }
}

impl Render for Card {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let session = self.shared.session.read(cx);
        let Some((current, shown)) = session.simulation().and_then(|current| Some((current, self.shown(current)?)))
        else {
            return div();
        };
        let header = self.header(current, &shown);
        let game = current.game().clone();
        let panel = match self.tab {
            Tab::Attributes => self.attributes(&game, &shown, window, cx),
            Tab::Import => self.import(&game, cx),
        };
        let popup = self.shared.session.clone();
        let measure =
            canvas(move |bounds, _, cx| popup.update(cx, |session, _| session.popup = bounds), |_, (), _, _| {});
        let close = div()
            .id("mutate-close")
            .tab_index(0)
            .focus_visible(|style| outline(style).opacity(1.0))
            .absolute()
            .right(u(8.0))
            .top(u(8.0))
            .opacity(0.6)
            .hover(|style| style.opacity(1.0))
            .on_click(cx.listener(|_, _, _, cx| cx.emit(Closed)))
            .child(texture("eveicon/system_icons/close_16px", 14.0));
        let card = div()
            .id("mutate")
            .track_focus(&self.focus)
            .occlude()
            .relative()
            .w(u(WIDTH))
            .flex()
            .flex_col()
            .px(u(PADDING))
            .pt(u(10.0))
            .pb(u(6.0))
            .border_1()
            .border_color(rgb(theme::BORDER))
            .bg(rgb(theme::BACKGROUND))
            .shadow_lg()
            .text_size(u(13.0))
            .line_height(relative(1.362))
            .on_action(cx.listener(|this, _: &Close, _, cx| this.escape(cx)))
            // Before what is focused takes it as a press.
            .capture_key_down(cx.listener(|this, event, _, cx| this.pick_by_key(event, cx)))
            // Tab closes the open list, as on the website.
            .on_action(cx.listener(|this, _: &FocusNext, _, cx| this.close_picker(cx)))
            .on_action(cx.listener(|this, _: &FocusPrevious, _, cx| this.close_picker(cx)))
            .on_mouse_down_out(cx.listener(|this, event, _, cx| this.outside(event, cx)))
            .child(measure.absolute().top_0().left_0().size_full())
            .child(header)
            .child(self.tabs(cx))
            .child(panel.flex().flex_col().gap(u(10.0)).pt(u(10.0)).pb(u(6.0)))
            .child(close);
        let gap = window.rem_size() * GAP;
        let card = beside(self.asked.anchor, self.asked.left, gap, card);
        div().absolute().child(deferred(card).with_priority(1))
    }
}

/// A slot as EVE names it, like "Mid Slot 2".
fn slot_name(slot: Slot) -> String {
    match slot {
        Slot::High(index) => format!("High Slot {}", index + 1),
        Slot::Medium(index) => format!("Mid Slot {}", index + 1),
        Slot::Low(index) => format!("Low Slot {}", index + 1),
        Slot::DroneBay => "Drone Bay".to_owned(),
        _ => "Cargo".to_owned(),
    }
}
