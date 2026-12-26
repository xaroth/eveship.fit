use std::collections::HashMap;

use fitting::{Placement, Simulation, Slot, Subject};
use gpui::{
    App, ClickEvent, Context, DragMoveEvent, FocusHandle, IntoElement, MouseButton, MouseDownEvent, MouseMoveEvent,
    Pixels, Point, Rgba, Window, canvas, div, point, prelude::*, px, rgb, rgba,
};

use super::{
    WHEEL,
    arrange::Arrangement,
    dragged::{Dragged, Onto, copies},
    info::{self, Side},
    slot::type_tooltip,
    statistics::fill,
    wheel::{UNITS, polar},
};
use crate::{
    layout::Shared,
    textures::{Paint, Source},
    theme,
    ui::{Entry, icon, outline, texture, type_icon, u},
};

const RADIUS: f32 = 319.0;
/// Of the first slot, from the top, and from there to the next.
const FIRST: f32 = 96.0;
const STEP: f32 = 6.0;
const SIZE: f32 = 32.0;
const ACTION_SIZE: f32 = 13.0;
/// Around an action, which its disc and hit area have more.
const ACTION_PADDING: f32 = 2.0;
/// The market group of boosters.
const BOOSTERS: i32 = 977;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
enum Kind {
    Implant,
    Booster,
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct Place {
    kind: Kind,
    position: usize,
    /// Nothing for the empty booster slot, which takes any.
    slot: Option<Slot>,
    type_id: Option<i32>,
}

/// What the pointer is on: a place, and one of its actions.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
struct Target {
    kind: Kind,
    position: usize,
    action: Option<Action>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
enum Action {
    Unfit,
    Info,
    /// Between a slot and its actions, which only keeps them there.
    Bridge,
}

const ACTIONS: [(Action, &str); 2] = [(Action::Unfit, "icons/38_16_200"), (Action::Info, "icons/38_16_208")];

/// The implants and boosters, on tracks at the sides of the wheel.
pub struct Augmentations {
    shared: Shared,
    hovered: Option<Target>,
    /// Of what the keys reach.
    keys: HashMap<Target, FocusHandle>,
    /// The hover is where the keys are, and not where the pointer is.
    keyed: bool,
}

impl Kind {
    fn angle(self, position: f32) -> f32 {
        let angle = FIRST + STEP * position;
        if self == Self::Implant { -angle } else { angle }
    }
}

fn middle() -> (f32, f32) {
    (WHEEL.0 + UNITS / 2.0, WHEEL.1 + UNITS / 2.0)
}

fn at(kind: Kind, position: f32, radius: f32) -> (f32, f32) {
    let (x, y) = polar(kind.angle(position), radius);
    (middle().0 + x, middle().1 + y)
}

/// How far from the middle an action is.
fn action_radius(index: usize) -> f32 {
    RADIUS - 22.0 - ACTION_SIZE / 2.0 - index as f32 * (ACTION_SIZE + 2.0)
}

fn places(simulation: &Simulation) -> Vec<Place> {
    let fitted = |slot| simulation.content(slot).map(|content| content.type_id);
    let implants: Vec<Slot> = (1..=10).map(Slot::Implant).collect();
    let boosters = simulation.boosters();
    let mut places = Vec::new();
    // What is not flown by a pilot only shows what it wrongly has.
    let piloted = simulation.is_piloted();
    if piloted || implants.iter().any(|&slot| fitted(slot).is_some()) {
        places.extend(implants.into_iter().enumerate().map(|(position, slot)| Place {
            kind: Kind::Implant,
            position,
            slot: Some(slot),
            type_id: fitted(slot),
        }));
    }
    let empty = piloted.then_some(None);
    places.extend(boosters.into_iter().map(Some).chain(empty).enumerate().map(|(position, slot)| Place {
        kind: Kind::Booster,
        position,
        slot,
        type_id: slot.and_then(fitted),
    }));
    places
}

impl Augmentations {
    pub fn new(shared: Shared, cx: &mut Context<Self>) -> Self {
        cx.observe(&shared.session, |_, _, cx| cx.notify()).detach();
        Self { shared, hovered: None, keys: HashMap::new(), keyed: false }
    }

    fn places(&self, cx: &Context<Self>) -> Vec<Place> {
        self.shared.session.read(cx).simulation().map(places).unwrap_or_default()
    }

    fn hit(&self, position: Point<Pixels>, cx: &Context<Self>) -> Option<(Target, Place)> {
        let (x, y) = cx.global::<Arrangement>().locate(position);
        let (x, y) = (x - middle().0, y - middle().1);
        let (angle, radius) = (x.atan2(-y).to_degrees(), x.hypot(y));
        let places = self.places(cx);
        let target = |place: &Place, action| (Target { kind: place.kind, position: place.position, action }, *place);
        let slot = places.iter().find(|place| {
            let away = (angle - place.kind.angle(place.position as f32)).abs();
            away <= STEP / 2.0 && (radius - RADIUS).abs() <= SIZE / 2.0
        });
        // The actions are only there for the slot the pointer is on already, and go over its neighbours.
        let hovered = self.hovered.and_then(|hovered| {
            let same = |place: &&Place| (place.kind, place.position) == (hovered.kind, hovered.position);
            places.iter().find(same).filter(|place| place.type_id.is_some())
        });
        if let Some(place) = hovered {
            let (sin, cos) = place.kind.angle(place.position as f32).to_radians().sin_cos();
            // From the middle of the slot to that of the wheel, and to the side.
            let (inward, across) = (RADIUS - (x * sin - y * cos), x * cos + y * sin);
            let reach = ACTION_SIZE / 2.0 + ACTION_PADDING;
            for (index, (action, _)) in ACTIONS.into_iter().enumerate() {
                if across.hypot(inward - (RADIUS - action_radius(index))) <= reach {
                    return Some(target(place, Some(action)));
                }
            }
            let innermost = RADIUS - action_radius(ACTIONS.len() - 1) + reach;
            let is_own = slot.is_some_and(|slot| (slot.kind, slot.position) == (place.kind, place.position));
            if !is_own && across.abs() <= SIZE / 2.0 && (0.0..=innermost).contains(&inward) {
                return Some(target(place, Some(Action::Bridge)));
            }
        }
        slot.map(|place| target(place, None))
    }

    fn hover(&mut self, event: &MouseMoveEvent, cx: &mut Context<Self>) {
        self.keyed = false;
        let target = self.hit(event.position, cx).map(|(target, _)| target);
        if target != self.hovered {
            self.hovered = target;
            cx.notify();
        }
    }

    fn click(&mut self, event: &ClickEvent, cx: &mut Context<Self>) {
        let Some((target, place)) = self.hit(event.position(), cx) else { return };
        self.act(target.action, place, cx);
    }

    fn act(&mut self, action: Option<Action>, place: Place, cx: &mut Context<Self>) {
        match (action, place.slot) {
            (Some(Action::Unfit), Some(slot)) => {
                self.shared.session.update(cx, |session, cx| session.edit(|current| current.without(slot), cx));
            }
            (Some(Action::Info), _) => {
                if let Some(what) = self.subject(&place, cx) {
                    let side = Self::side(place.kind);
                    let at = at(place.kind, place.position as f32, action_radius(1));
                    let anchor = cx.global::<Arrangement>().square(at, ACTION_SIZE);
                    info::show(&self.shared.session, what, anchor, side, cx);
                }
            }
            (Some(_), _) => {}
            (None, _) => self.browse(place, cx),
        }
    }

    /// Shows what the keys are on as the pointer would, and gives what they can reach, which is painted.
    fn keys(&mut self, window: &Window, cx: &mut Context<Self>) -> Vec<gpui::Stateful<gpui::Div>> {
        let focused = self.keys.iter().find(|(_, focus)| focus.is_focused(window)).map(|(&target, _)| target);
        match focused.filter(|_| window.last_input_was_keyboard()) {
            Some(target) => (self.hovered, self.keyed) = (Some(target), true),
            None if std::mem::take(&mut self.keyed) => self.hovered = None,
            None => {}
        }
        let mut keys = Vec::new();
        for place in self.places(cx) {
            let filled = place.type_id.is_some();
            let actions = ACTIONS.iter().enumerate().filter(|_| filled);
            let actions = actions.map(|(index, &(action, _))| (Some(action), action_radius(index), ACTION_SIZE));
            for (action, radius, size) in std::iter::once((None, RADIUS, SIZE)).chain(actions) {
                let target = Target { kind: place.kind, position: place.position, action };
                let focus = self.keys.entry(target).or_insert_with(|| cx.focus_handle().tab_index(0).tab_stop(true));
                let (x, y) = at(place.kind, place.position as f32, radius);
                let key = div()
                    .id(("augmentation-key", keys.len()))
                    .track_focus(focus)
                    .absolute()
                    .left(u(x - size / 2.0))
                    .top(u(y - size / 2.0))
                    .size(u(size))
                    // Not the whole layer, which would take the drops of the wheel from under it.
                    .when(action.is_none(), |key| {
                        key.on_drop(cx.listener(|this, dragged: &Dragged, window, cx| this.drop(*dragged, window, cx)))
                    })
                    // A slot lights up as under the pointer.
                    .when(action.is_some(), |key| key.focus_visible(outline))
                    .on_click(cx.listener(move |this, event: &ClickEvent, _, cx| {
                        // Those of the pointer are the layer's.
                        if matches!(event, ClickEvent::Keyboard(_)) {
                            cx.stop_propagation();
                            this.act(action, place, cx);
                        }
                    }));
                keys.push(key);
            }
        }
        keys
    }

    /// What Show Info is about, for a filled slot.
    fn subject(&self, place: &Place, cx: &App) -> Option<(i32, Subject)> {
        let current = self.shared.session.read(cx).simulation()?;
        let at = current.fit().items.iter().position(|item| Some(item.slot) == place.slot)?;
        Some((place.type_id?, Subject::Item(at)))
    }

    /// Which side of its slot the card goes.
    fn side(kind: Kind) -> Side {
        if kind == Kind::Implant { Side::Right } else { Side::Left }
    }

    fn browse(&self, place: Place, cx: &mut Context<Self>) {
        // No booster is for slot 0, so that only opens the list.
        let slot = place.slot.unwrap_or(Slot::Booster(0));
        self.shared.session.update(cx, |session, cx| session.browse(slot, cx));
    }

    fn menu(&mut self, event: &MouseDownEvent, cx: &mut Context<Self>) {
        let Some((_, place)) = self.hit(event.position, cx) else { return };
        let mut entries = Vec::new();
        if let Some(what) = self.subject(&place, cx) {
            let at = at(place.kind, place.position as f32, RADIUS);
            let anchor = cx.global::<Arrangement>().square(at, SIZE);
            let entry = info::entry("Show Info", &self.shared.session, what, anchor, Self::side(place.kind));
            entries.extend([entry, Entry::Separator]);
        }
        let this = cx.entity();
        entries
            .push(Entry::new("Set Filter for Slot", move |_, cx| this.update(cx, |this, cx| this.browse(place, cx))));
        if let (Some(slot), Some(_)) = (place.slot, place.type_id) {
            let edit = |change: fn(&Simulation, Slot) -> Option<fitting::Fit>| {
                let session = self.shared.session.clone();
                move |_: &mut Window, cx: &mut gpui::App| {
                    session.update(cx, |session, cx| session.edit(|current| change(current, slot), cx));
                }
            };
            entries.push(Entry::new("Unfit", edit(Simulation::without)).icon("icons/38_16_200"));
            entries.push(Entry::new("Move to Cargo", edit(Simulation::with_unfit_to_cargo)));
        }
        self.shared.overlays.update(cx, |overlays, cx| overlays.open_menu(event.position, entries, cx));
    }

    /// Where a type goes that is let go here.
    fn onto(&self, dragged: Dragged, position: Point<Pixels>, cx: &Context<Self>) -> Option<Onto> {
        let (Dragged::Type(type_id) | Dragged::Stored(_, type_id)) = dragged else { return None };
        let (_, place) = self.hit(position, cx)?;
        let placement = self.shared.session.read(cx).game()?.placement(type_id)?;
        let fits = match placement {
            Placement::Slot(slot @ Slot::Implant(_)) => place.slot == Some(slot),
            Placement::Slot(Slot::Booster(_)) => place.kind == Kind::Booster,
            _ => false,
        };
        fits.then_some(Onto::Hull)
    }

    fn drag(&mut self, event: &DragMoveEvent<Dragged>, cx: &mut Context<Self>) {
        let dragged = *event.drag(cx);
        // The wheel takes care of the rest.
        if let Some(onto) = self.onto(dragged, event.event.position, cx) {
            let copy = copies(event.event.modifiers);
            self.shared.session.update(cx, |session, cx| dragged.preview(Some(onto), copy, session, cx));
        }
    }

    fn drop(&mut self, dragged: Dragged, window: &Window, cx: &mut Context<Self>) {
        if let Some(onto) = self.onto(dragged, window.mouse_position(), cx) {
            let copy = copies(window.modifiers());
            self.shared.session.update(cx, |session, cx| dragged.drop(onto, copy, session, cx));
        }
    }

    fn icons(&self, place: &Place, preview: bool) -> impl IntoIterator<Item = gpui::AnyElement> + use<> {
        let mut parts = Vec::new();
        let (x, y) = at(place.kind, place.position as f32, RADIUS);
        let centred = |(x, y): (f32, f32), size: f32| {
            let corner = div().absolute().left(u(x - size / 2.0)).top(u(y - size / 2.0)).size(u(size));
            corner.flex().items_center().justify_center()
        };
        match (place.type_id, place.slot) {
            (Some(type_id), _) => parts.push(centred((x, y), 28.0).child(type_icon(type_id, 28.0)).into_any_element()),
            (None, Some(Slot::Implant(number))) => {
                let number = div().text_color(rgb(theme::MUTED)).opacity(0.6).child(number.to_string());
                parts.push(centred((x, y), 28.0).child(number).into_any_element());
            }
            _ => {}
        }
        let hovered = self.hovered.filter(|target| (target.kind, target.position) == (place.kind, place.position));
        if let (Some(target), Some(_), false) = (hovered, place.type_id, preview) {
            for (index, (action, name)) in ACTIONS.into_iter().enumerate() {
                let at = at(place.kind, place.position as f32, action_radius(index));
                let opacity = if target.action == Some(action) { 1.0 } else { 0.6 };
                let sign = div().opacity(opacity).child(texture(name, ACTION_SIZE));
                let disc = centred(at, ACTION_SIZE + 2.0 * ACTION_PADDING).rounded_full().bg(rgb(theme::AUGMENTATION));
                parts.push(disc.child(sign).into_any_element());
            }
        }
        parts
    }

    fn tooltip(&self, places: &[Place], cx: &Context<Self>) -> Option<gpui::AnyElement> {
        let target = self.hovered.filter(|_| !cx.has_active_drag())?;
        let place = places.iter().find(|place| (place.kind, place.position) == (target.kind, target.position))?;
        let session = self.shared.session.read(cx);
        let name = if place.kind == Kind::Implant { "Implant Slot" } else { "Booster Slot" };
        let number = match place.slot {
            Some(Slot::Implant(index)) => format!(" {index}"),
            Some(Slot::Booster(index)) => format!(" {index}"),
            _ => String::new(),
        };
        let content = match (target.action, place.type_id) {
            (Some(Action::Bridge), _) => return None,
            (Some(Action::Unfit), _) => div().child("Unfit"),
            (Some(Action::Info), _) => div().child("Show Info"),
            (None, Some(type_id)) => type_tooltip(session.game()?, type_id).child(format!("{name}{number}")),
            (None, None) => div().child(format!("Empty {name}{number}")),
        };
        let (x, y) = at(place.kind, place.position as f32, RADIUS);
        Some(super::tooltip_at((x, y - SIZE / 2.0), content, cx))
    }
}

impl Render for Augmentations {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let keys = self.keys(window, cx);
        let session = self.shared.session.read(cx);
        let layer = div().id("augmentations").absolute().left_0().top_0().size_full();
        let Some(shown) = session.shown() else { return layer };
        let places = places(shown);
        let previewed = |place: &Place| {
            session.is_preview()
                && place.slot.is_some_and(|slot| {
                    let before = session.simulation().and_then(|current| current.content(slot));
                    before.map(|content| content.type_id) != place.type_id
                })
        };
        let previewed: Vec<bool> = places.iter().map(previewed).collect();
        let count = |kind| places.iter().filter(|place| place.kind == kind).count();
        let tracks: Vec<(Kind, usize)> = [Kind::Implant, Kind::Booster]
            .map(|kind| (kind, count(kind)))
            .into_iter()
            .filter(|(_, n)| *n > 0)
            .collect();
        let tiles: Vec<_> = places
            .iter()
            .zip(&previewed)
            .map(|(place, &preview)| {
                let hovered = self.hovered.is_some_and(|one| (one.kind, one.position) == (place.kind, place.position));
                let fill = if hovered { theme::AUGMENTATION_HOVER } else { theme::AUGMENTATION };
                let edge = match place.type_id {
                    _ if preview => theme::BUTTON_ACTIVE_EDGE,
                    Some(_) => theme::AUGMENTATION_FILLED_EDGE,
                    None => theme::AUGMENTATION_EDGE,
                };
                (place.kind, place.position, rgb(fill), rgb(edge))
            })
            .collect();
        let signs = tracks.iter().map(|&(kind, _)| {
            let (source, size, radius, paint, opacity) = match kind {
                Kind::Implant => (Source::Ui("windowicons/augmentations"), 30.0, 323.0, Paint::Plain, 0.8),
                Kind::Booster => (Source::MarketGroup(BOOSTERS), 22.0, RADIUS, Paint::Grey, 0.7),
            };
            let (x, y) = at(kind, -1.3, radius);
            let corner = div().absolute().left(u(x - size / 2.0)).top(u(y - size / 2.0));
            corner.opacity(opacity).child(icon(source, size, paint))
        });
        let signs: Vec<_> = signs.collect();
        let icons: Vec<_> =
            places.iter().zip(&previewed).flat_map(|(place, &preview)| self.icons(place, preview)).collect();
        let dragged = self.hovered.filter(|target| target.action.is_none()).and_then(|target| {
            let place = places.iter().find(|one| (one.kind, one.position) == (target.kind, target.position))?;
            Some(Dragged::Slot(place.slot?, place.type_id?))
        });
        let tooltip = self.tooltip(&places, cx);
        layer
            .on_mouse_move(cx.listener(|this, event, _, cx| this.hover(event, cx)))
            .on_hover(cx.listener(|this, over: &bool, _, cx| {
                if !over && !this.keyed && this.hovered.take().is_some() {
                    cx.notify();
                }
            }))
            .on_click(cx.listener(|this, event, _, cx| this.click(event, cx)))
            .on_mouse_down(MouseButton::Right, cx.listener(|this, event, _, cx| this.menu(event, cx)))
            .on_drag_move(cx.listener(|this, event, _, cx| this.drag(event, cx)))
            .when_some(dragged, |layer, dragged| layer.on_drag(dragged, Dragged::image))
            .child(
                canvas(
                    |_, _, _| (),
                    move |bounds, (), window, _| {
                        let unit = f32::from(window.rem_size());
                        let place = |(x, y): (f32, f32)| bounds.origin + point(px(x * unit), px(y * unit));
                        for &(kind, length) in &tracks {
                            paint_track(kind, length, &place, window);
                        }
                        for (kind, position, fill, edge) in tiles {
                            paint_tile(kind, position, (fill, edge), &place, window);
                        }
                    },
                )
                .absolute()
                .left_0()
                .top_0()
                .size_full(),
            )
            .children(signs)
            .children(icons)
            .children(keys)
            .children(tooltip)
    }
}

type ToScreen<'a> = &'a dyn Fn((f32, f32)) -> Point<Pixels>;

/// A thick arc with round ends.
fn paint_track(kind: Kind, length: usize, place: ToScreen, window: &mut Window) {
    const HALF: f32 = 19.5;
    let (from, to) = (-0.35, length as f32 - 0.65);
    let steps = 8 * length;
    let along = |radius: f32, step: usize| at(kind, from + (to - from) * step as f32 / steps as f32, radius);
    // Half a circle around an end, seen from the outer to the inner side.
    let cap = |position: f32, side: f32| {
        let (x, y) = at(kind, position, RADIUS);
        let turned = kind.angle(position);
        (1..12).map(move |step| {
            let (dx, dy) = polar(turned + side * step as f32 * 15.0, HALF);
            (x + dx, y + dy)
        })
    };
    let onward = if kind == Kind::Implant { -1.0 } else { 1.0 };
    let outer = (0..=steps).map(|step| along(RADIUS + HALF, step));
    let inner = (0..=steps).rev().map(|step| along(RADIUS - HALF, step));
    let start: Vec<_> = cap(from, -onward).collect();
    let outline = outer.chain(cap(to, onward)).chain(inner).chain(start.into_iter().rev());
    let outline: Vec<_> = outline.map(place).collect();
    fill(&outline, rgba(0xffffff12), window);
}

/// A slot, turned to the middle of the wheel.
fn paint_tile(kind: Kind, position: usize, (inside, edge): (Rgba, Rgba), place: ToScreen, window: &mut Window) {
    let (x, y) = at(kind, position as f32, RADIUS);
    let (sin, cos) = kind.angle(position as f32).to_radians().sin_cos();
    let square = |half: f32| {
        [(-half, -half), (half, -half), (half, half), (-half, half)]
            .map(|(dx, dy)| place((x + dx * cos - dy * sin, y + dx * sin + dy * cos)))
    };
    let half = SIZE / 2.0 - 1.5;
    fill(&square(half), edge, window);
    fill(&square(half - 1.0), inside, window);
}
