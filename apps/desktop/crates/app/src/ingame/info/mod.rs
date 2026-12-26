//! EVE's Show Info, next to what asked for it, as the website has it.

mod variations;

use std::collections::HashMap;

use fitting::format::{Rounding, number};
use fitting::{Info, Place, Simulation, Slot, Subject};
use gpui::{
    App, AppContext as _, Bounds, Context, Div, Entity, EventEmitter, FocusHandle, IntoElement, MouseDownEvent, Pixels,
    Render, ScrollHandle, Subscription, Task, Window, canvas, deferred, div, point, prelude::*, px, relative, rgb,
};

use super::{WHEEL, wheel::UNITS};
use crate::{
    layout::Shared,
    root::{Close, SIZE},
    session::{Session, ShowInfo},
    textures::{Paint, Source},
    theme,
    ui::{Entry, Reach, beside, icon, outline, scrollbar, texture, type_icon, u},
};

pub const ICON: &str = "icons/38_16_208";

/// Of the card, in EVE's pixels.
const WIDTH: f32 = 330.0;
const PADDING: f32 = 12.0;
/// Between the card and what it is beside.
const GAP: f32 = 8.0;

/// Which side of what asked for it the card goes.
#[derive(Clone, Copy, Debug)]
pub enum Side {
    Left,
    Right,
    /// Towards the middle of the wheel.
    Inward,
}

/// Asks for the card beside `anchor`.
pub fn show(
    session: &Entity<Session>,
    (type_id, subject): (i32, Subject),
    anchor: Bounds<Pixels>,
    side: Side,
    window: &Window,
    cx: &mut App,
) {
    let middle = window.viewport_size().width * ((WHEEL.0 + UNITS / 2.0) / SIZE.0);
    let left = match side {
        Side::Left => true,
        Side::Right => false,
        Side::Inward => anchor.center().x > middle,
    };
    session.update(cx, |_, cx| cx.emit(ShowInfo { type_id, subject, anchor, left }));
}

/// The menu entry that does the same.
pub fn entry(
    label: &'static str,
    session: &Entity<Session>,
    what: (i32, Subject),
    anchor: Bounds<Pixels>,
    side: Side,
) -> Entry {
    let session = session.clone();
    Entry::new(label, move |window, cx| show(&session, what, anchor, side, window, cx)).icon(ICON)
}

/// A slot as EVE names it, like "Mid Slot 2".
fn slot_name(slot: Slot) -> String {
    match slot {
        Slot::High(index) => format!("High Slot {}", index + 1),
        Slot::Medium(index) => format!("Mid Slot {}", index + 1),
        Slot::Low(index) => format!("Low Slot {}", index + 1),
        Slot::Rig(index) => format!("Rig Slot {}", index + 1),
        Slot::Subsystem(index) => format!("Subsystem Slot {}", index + 1),
        Slot::Service(index) => format!("Service Slot {}", index + 1),
        Slot::FighterTube(index) => format!("Fighter Tube {}", index + 1),
        Slot::Implant(number) => format!("Implant Slot {number}"),
        Slot::Booster(number) => format!("Booster Slot {number}"),
        Slot::DroneBay => "Drone Bay".to_owned(),
        Slot::FighterBay => "Fighter Bay".to_owned(),
        Slot::Cargo => "Cargo".to_owned(),
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Tab {
    Attributes,
    Variations,
}

pub struct Card {
    shared: Shared,
    asked: ShowInfo,
    tab: Tab,
    /// Of the asked type, by meta group.
    variations: Vec<(String, Vec<i32>)>,
    /// The variation the pointer is on.
    hovered: Option<i32>,
    /// Of the variations, for the keys.
    keys: HashMap<i32, (FocusHandle, [Subscription; 2])>,
    scroll: ScrollHandle,
    asking_price: Option<Task<()>>,
    focus: FocusHandle,
    /// Gets the focus back.
    before: Option<FocusHandle>,
}

/// The card is done.
pub struct Closed;

impl EventEmitter<Closed> for Card {}

impl Card {
    #[cfg(test)]
    pub fn asked(&self) -> ShowInfo {
        self.asked
    }

    pub fn new(shared: Shared, asked: ShowInfo, window: &mut Window, cx: &mut Context<Self>) -> Self {
        cx.observe(&shared.session, |this, session, cx| {
            if session.read(cx).simulation().is_some_and(|current| this.is_gone(current)) {
                cx.emit(Closed);
            }
            cx.notify();
        })
        .detach();
        let before = window.focused(cx);
        let focus = cx.focus_handle();
        focus.focus(window, cx);
        let mut card = Self {
            shared,
            asked,
            tab: Tab::Attributes,
            variations: Vec::new(),
            hovered: None,
            keys: HashMap::new(),
            scroll: ScrollHandle::new(),
            asking_price: None,
            focus,
            before,
        };
        card.about(asked.type_id, cx);
        card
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

    /// The item it was opened for is no longer there.
    fn is_gone(&self, current: &Simulation) -> bool {
        let Subject::Item(at) = self.asked.subject else { return false };
        let type_id = self.asked.type_id;
        current.fit().items.get(at).is_none_or(|item| {
            item.type_id != type_id && item.charge.as_ref().is_none_or(|charge| charge.type_id != type_id)
        })
    }

    fn about(&mut self, type_id: i32, cx: &mut Context<Self>) {
        self.asked.type_id = type_id;
        self.keys.clear();
        let game = self.shared.session.read(cx).game();
        self.variations = game.map(|game| game.variations(type_id)).unwrap_or_default();
        let clients = self.shared.clients.clone();
        self.asking_price = clients.known_price(type_id).is_none().then(|| {
            cx.spawn(async move |this, cx| {
                if let Err(error) = cx.background_spawn(async move { clients.price(type_id) }).await {
                    eprintln!("Cannot get a price: {error:#}");
                }
                let _ = this.update(cx, |_, cx| cx.notify());
            })
        });
        cx.notify();
    }

    fn header(&self, name: &str, info: &Info, cx: &Context<Self>) -> Div {
        let muted = || div().text_color(rgb(theme::MUTED));
        let game = self.shared.session.read(cx).game();
        let mutated = info.mutated_from.and_then(|base| game?.type_name(base));
        let price = self.shared.clients.known_price(self.asked.type_id).flatten();
        let place = match info.place {
            Place::Hull => "Hull".to_owned(),
            Place::NotFitted => "Not fitted".to_owned(),
            Place::Fitted(slot) => format!("Fitted · {}", slot_name(slot)),
            Place::Loaded(slot) => format!("Loaded · {}", slot_name(slot)),
        };
        let title = div()
            .min_w_0()
            .flex()
            .flex_col()
            .gap(u(2.0))
            .child(name.to_owned())
            .children(mutated.map(|base| muted().child(format!("Mutated {base}"))))
            .children(
                price.map(|price| muted().child(format!("{} ISK Est. price", number(price, 0, Rounding::Nearest)))),
            )
            .child(place);
        div()
            .flex()
            .flex_none()
            .items_center()
            .gap(u(10.0))
            .pl(u(PADDING))
            .pr(u(PADDING + 16.0))
            .child(type_icon(self.asked.type_id, 64.0))
            .child(title)
    }

    fn tabs(&self, shown: Tab, cx: &Context<Self>) -> Div {
        let tab = |id: &'static str, label: &'static str, tab: Tab| {
            let selected = shown == tab;
            div()
                .id(id)
                .reach()
                .relative()
                .pt(u(4.0))
                .pb(u(6.0))
                .text_color(rgb(if selected { theme::TEXT } else { theme::MUTED }))
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.tab = tab;
                    this.hovered = None;
                    this.scroll.set_offset(point(px(0.0), px(0.0)));
                    this.shared.session.update(cx, |session, cx| session.clear_preview(cx));
                    cx.notify();
                }))
                .child(label)
                .when(selected, |tab| {
                    let line = div().absolute().left_0().bottom_0().w_full().h(u(2.0));
                    tab.child(line.bg(rgb(theme::BUTTON_ACTIVE_EDGE)))
                })
        };
        let variations = self.variations.iter().map(|(_, types)| types.len()).sum::<usize>() > 1;
        div()
            .flex()
            .flex_none()
            .gap(u(16.0))
            .mx(u(PADDING))
            .mt(u(8.0))
            .border_b_1()
            .border_color(rgb(theme::INPUT_BORDER))
            .child(tab("info-attributes", "Attributes", Tab::Attributes))
            .children(variations.then(|| tab("info-variations", "Variations", Tab::Variations)))
    }

    fn attributes(info: &Info) -> Vec<gpui::AnyElement> {
        let rows = info.attributes.iter().map(|attribute| {
            let color = match attribute.better {
                Some(true) => theme::GOOD,
                Some(false) => theme::BAD,
                None => theme::TEXT,
            };
            row()
                .id(("attribute", attribute.id as usize))
                .flex_none()
                .hover(|style| style.bg(rgb(theme::TREE_HOVER)))
                .child(
                    div()
                        .flex()
                        .min_w_0()
                        .items_center()
                        .gap(u(6.0))
                        .child(icon(Source::Attribute(attribute.id), 16.0, Paint::Plain))
                        .child(div().min_w_0().truncate().child(attribute.name.clone())),
                )
                .child(div().flex_none().text_color(rgb(color)).child(attribute.text.clone()))
                .into_any_element()
        });
        rows.collect()
    }

    fn outside(&mut self, _: &MouseDownEvent, cx: &mut Context<Self>) {
        if !self.shared.overlays.read(cx).is_open() {
            cx.emit(Closed);
        }
    }
}

fn row() -> Div {
    div().flex().items_center().justify_between().gap(u(8.0)).min_h(u(26.0)).px(u(PADDING))
}

impl Render for Card {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let session = self.shared.session.read(cx);
        let Some(game) = session.game().cloned() else { return div() };
        let info = game.info(self.asked.type_id, self.asked.subject, session.simulation());
        let name = game.type_name(self.asked.type_id).unwrap_or("Unknown");
        let has_variations = self.variations.iter().map(|(_, types)| types.len()).sum::<usize>() > 1;
        let tab = if has_variations { self.tab } else { Tab::Attributes };
        let rows = match tab {
            Tab::Attributes => Self::attributes(&info),
            Tab::Variations => self.variation_rows(&info, window, cx),
        };
        let header = self.header(name, &info, cx);

        let popup = self.shared.session.clone();
        let measure =
            canvas(move |bounds, _, cx| popup.update(cx, |session, _| session.popup = bounds), |_, (), _, _| {});
        let close = div()
            .id("info-close")
            .tab_index(0)
            .focus_visible(|style| outline(style).opacity(1.0))
            .absolute()
            .right(u(8.0))
            .top(u(8.0))
            .opacity(0.6)
            .hover(|style| style.opacity(1.0))
            .on_click(cx.listener(|_, _, _, cx| cx.emit(Closed)))
            .child(texture("eveicon/system_icons/close_16px", 14.0));
        let list = div()
            .id("info-list")
            .track_scroll(&self.scroll)
            .overflow_y_scroll()
            .min_h_0()
            .flex()
            .flex_col()
            .text_size(u(11.0))
            .children(rows);
        let bar = scrollbar(&self.scroll, f32::from(window.rem_size()));
        let list = div().relative().min_h_0().flex().flex_col().mt(u(4.0)).child(list).child(bar);
        let most = (window.viewport_size().height - px(16.0)).min(u(460.0).to_pixels(window.rem_size()));
        let card = div()
            .id("info")
            .track_focus(&self.focus)
            .occlude()
            .relative()
            .w(u(WIDTH))
            .max_h(most)
            .flex()
            .flex_col()
            .pt(u(10.0))
            .pb(u(6.0))
            .border_1()
            .border_color(rgb(theme::BORDER))
            .bg(rgb(theme::BACKGROUND))
            .shadow_lg()
            .text_size(u(13.0))
            .line_height(relative(1.362))
            .on_action(cx.listener(|this, _: &Close, _, cx| {
                if this.shared.overlays.read(cx).is_open() {
                    cx.propagate();
                } else {
                    cx.emit(Closed);
                }
            }))
            .on_mouse_down_out(cx.listener(|this, event, _, cx| this.outside(event, cx)))
            .child(measure.absolute().top_0().left_0().size_full())
            .child(header)
            .child(self.tabs(tab, cx))
            .child(list)
            .child(close);
        let gap = window.rem_size() * GAP;
        let card = beside(self.asked.anchor, self.asked.left, gap, card);
        div().absolute().child(deferred(card).with_priority(1))
    }
}
