mod canvas;
mod hull;
mod pieces;

use std::cell::Cell;
use std::collections::HashMap;
use std::rc::Rc;
use std::sync::Arc;

use fitting::{Simulation, Slot, Subject};
use gpui::{
    Anchor, AnyElement, App, Bounds, ClickEvent, Context, Corners, DragMoveEvent, Entity, FocusHandle, IntoElement,
    MouseButton, MouseDownEvent, MouseMoveEvent, Pixels, Point, RenderImage, ScrollEvent, SharedString, Task, Window,
    anchored, canvas as paint, deferred, div, point, prelude::*, px, rgb, size,
};
use rayon::prelude::*;

use super::{
    dragged::{Dragged, Onto, copies},
    info::{self, Side},
    slot,
};
use crate::{
    layout::Shared,
    textures::Textures,
    theme,
    ui::{Entry, Reach, bubble, outline, steps_back, u},
};
use hull::Hull;
use pieces::{Action, Piece, Target};

/// The wheel is laid out in EVE's pixels, of which it is this many wide.
pub const UNITS: f32 = 572.0;
const HULL_INSET: f32 = 86.0;

/// A piece as drawn for a size of the wheel.
struct Baked {
    /// In pixels of the screen, from the top left of the wheel.
    bounds: Bounds<f32>,
    image: Arc<RenderImage>,
}

/// EVE's wheel with the modules around the hull.
///
/// GPUI cannot rotate, mask or tint an image, so the pieces are drawn on the CPU, and again only when they change.
pub struct Wheel {
    shared: Shared,
    /// What the pieces are drawn from; nothing while there is no data.
    textures: Option<Arc<Textures>>,
    hull: Entity<Hull>,
    /// In logical pixels.
    side: f32,
    /// In pixels of the screen.
    pixels: u32,
    /// The pieces shown, from back to front, and the size of the wheel they are drawn for.
    shown: Vec<Piece>,
    shown_pixels: u32,
    baked: HashMap<Piece, Baked>,
    baking: Option<Task<()>>,
    hover: Option<Target>,
    /// Of what the keys reach.
    keys: HashMap<Target, FocusHandle>,
    /// The hover is where the keys are, and not where the pointer is.
    keyed: bool,
    /// Where what the pointer carries would go, and whether as a copy.
    over: (Option<Onto>, bool),
    /// Where the pointer was, while it rotates the hull.
    drag: Option<Point<Pixels>>,
    /// Where the wheel was last drawn.
    bounds: Rc<Cell<Bounds<Pixels>>>,
}

impl Wheel {
    pub fn new(shared: Shared, cx: &mut Context<Self>) -> Self {
        cx.observe(&shared.session, |_, _, cx| cx.notify()).detach();
        cx.observe(&shared.overlays, |_, _, cx| cx.notify()).detach();
        Self {
            hull: cx.new(|cx| Hull::new(shared.session.clone(), cx)),
            shared,
            textures: None,
            side: 1.0,
            pixels: 1,
            shown: Vec::new(),
            shown_pixels: 1,
            baked: HashMap::new(),
            baking: None,
            hover: None,
            keys: HashMap::new(),
            keyed: false,
            over: (None, false),
            drag: None,
            bounds: Rc::default(),
        }
    }

    pub fn resize(&mut self, side: f32, scale_factor: f32, cx: &mut Context<Self>) {
        let pixels = ((side * scale_factor) as u32).max(1);
        if pixels != self.pixels {
            // A whole number of pixels, so they stay sharp.
            (self.side, self.pixels) = (pixels as f32 / scale_factor, pixels);
            self.hull.update(cx, |hull, cx| hull.resize(self.side, pixels, cx));
            cx.notify();
        }
    }

    /// Draws the pieces that changed in the background; what is shown stays until all are there.
    fn bake(&mut self, cx: &mut Context<Self>) {
        // Looks again when it is done.
        if self.baking.is_some() {
            return;
        }
        let session = self.shared.session.read(cx);
        let Some(textures) = session.data().map(|data| data.textures.clone()) else { return };
        let before = session.simulation().filter(|_| session.is_preview());
        let wanted = session.shown().map_or_else(pieces::empty, |shown| pieces::of(shown, before, self.hover));
        if self.textures.as_ref().is_none_or(|known| !Arc::ptr_eq(known, &textures)) {
            self.textures = Some(textures.clone());
            // None is this many wide, so all are drawn again.
            self.shown_pixels = 0;
        }
        let pixels = self.pixels;
        let resized = pixels != self.shown_pixels;
        if wanted == self.shown && !resized {
            return;
        }
        let missing: Vec<Piece> =
            wanted.iter().copied().filter(|piece| resized || !self.baked.contains_key(piece)).collect();
        if missing.is_empty() {
            self.show(wanted, pixels, Vec::new(), cx);
            return;
        }
        let baked = cx.background_spawn(async move {
            missing
                .into_par_iter()
                .map(|piece| (piece, piece.bake(&textures, pixels as f32 / UNITS)))
                .collect::<Vec<_>>()
        });
        self.baking = Some(cx.spawn(async move |this, cx| {
            let baked = baked.await;
            let _ = this.update(cx, |this, cx| {
                this.baking = None;
                this.show(wanted, pixels, baked, cx);
                cx.notify();
            });
        }));
    }

    fn show(&mut self, wanted: Vec<Piece>, pixels: u32, baked: Vec<(Piece, Baked)>, cx: &mut Context<Self>) {
        let resized = pixels != self.shown_pixels;
        let unused = self.baked.extract_if(|piece, _| resized || !wanted.contains(piece));
        // GPUI keeps an image on the GPU until it is told not to.
        let unused: Vec<_> = unused.map(|(_, baked)| baked.image).collect();
        for image in unused {
            cx.drop_image(image, None);
        }
        self.baked.extend(baked);
        (self.shown, self.shown_pixels) = (wanted, pixels);
    }

    /// Where the pointer is in EVE's pixels, from the middle of the wheel.
    fn locate(&self, position: Point<Pixels>) -> (f32, f32) {
        let from = position - self.bounds.get().center();
        let units = UNITS / self.side;
        (f32::from(from.x) * units, f32::from(from.y) * units)
    }

    fn target(&self, position: Point<Pixels>, cx: &App) -> Option<Target> {
        let simulation = self.shared.session.read(cx).simulation()?;
        pieces::hit(simulation, self.hover, self.locate(position))
    }

    fn over_hull(&self, position: Point<Pixels>) -> bool {
        let (x, y) = self.locate(position);
        x.hypot(y) < pieces::INNER_RADIUS
    }

    fn mouse_down(&mut self, event: &MouseDownEvent, cx: &mut Context<Self>) {
        if self.target(event.position, cx).is_none() && self.over_hull(event.position) {
            self.drag = Some(event.position);
        }
    }

    fn edit(&self, change: impl FnOnce(&Simulation) -> Option<fitting::Fit>, cx: &mut App) {
        self.shared.session.update(cx, |session, cx| session.edit(change, cx));
    }

    /// In the window, of a square around a place in EVE's pixels from the middle of the wheel.
    fn square(&self, (x, y): (f32, f32), size: f32) -> Bounds<Pixels> {
        let unit = self.side / UNITS;
        let corner = point(px((x - size / 2.0) * unit), px((y - size / 2.0) * unit));
        Bounds::new(self.bounds.get().center() + corner, gpui::size(px(size * unit), px(size * unit)))
    }

    /// Where a slot or one of its buttons is.
    fn place(&self, current: &Simulation, target: Target) -> Bounds<Pixels> {
        let found = pieces::targets(current).into_iter().find(|&(one, ..)| one == target);
        found.map_or_else(Bounds::default, |(_, at, size)| self.square(at, size))
    }

    fn info(&self, slot: Slot, action: Action, window: &Window, cx: &mut App) {
        let Some(current) = self.shared.session.read(cx).simulation() else { return };
        let Some(content) = current.content(slot) else { return };
        let type_id = if action == Action::ChargeInfo { content.charge } else { Some(content.type_id) };
        let at = current.fit().items.iter().position(|item| item.slot == slot);
        if let Some((type_id, at)) = type_id.zip(at) {
            let anchor = self.place(current, Target::Action(slot, action));
            info::show(&self.shared.session, (type_id, Subject::Item(at)), anchor, Side::Inward, window, cx);
        }
    }

    fn click(&mut self, event: &ClickEvent, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(target) = self.target(event.position(), cx) {
            self.act(target, event.modifiers().shift, window, cx);
        }
    }

    fn act(&mut self, target: Target, back: bool, window: &mut Window, cx: &mut Context<Self>) {
        match target {
            Target::Slot(slot) => slot::press(&self.shared.session, slot, back, cx),
            Target::Action(slot, action) => match action {
                Action::RemoveCharge => self.edit(|current| current.without_charge(slot), cx),
                Action::Unfit => self.edit(|current| current.without(slot), cx),
                Action::Power => self.edit(|current| slot::toggled_power(current, slot), cx),
                Action::ChargeInfo | Action::Info => self.info(slot, action, window, cx),
                Action::Module => {}
            },
            Target::Mode(mode) => self.edit(|current| Some(current.with_mode(mode)), cx),
        }
    }

    fn menu(&mut self, event: &MouseDownEvent, cx: &mut Context<Self>) {
        let session = self.shared.session.read(cx);
        let Some(current) = session.simulation() else { return };
        let strip = |label, to_cargo| {
            let session = self.shared.session.clone();
            Entry::new(label, move |_, cx| {
                session.update(cx, |session, cx| session.edit(|current| current.with_stripped(to_cargo), cx));
            })
        };
        let entries = match self.target(event.position, cx) {
            Some(Target::Slot(slot) | Target::Action(slot, _)) => {
                slot::menu(&self.shared.session, current, slot, self.place(current, Target::Slot(slot)))
            }
            None if self.over_hull(event.position) => vec![
                info::entry(
                    "Show Info",
                    &self.shared.session,
                    (current.fit().ship.type_id, Subject::Hull),
                    // As large as what the website takes to be the hull.
                    self.square((0.0, 0.0), UNITS - 2.0 * HULL_INSET),
                    Side::Right,
                ),
                Entry::Separator,
                strip("Strip Fitting", false),
                strip("Strip to Cargo", true),
            ],
            Some(Target::Mode(_)) | None => return,
        };
        self.shared.overlays.update(cx, |overlays, cx| overlays.open_menu(event.position, entries, cx));
    }

    /// Where something goes that is let go here.
    fn onto(&self, dragged: Dragged, position: Point<Pixels>, cx: &App) -> Option<Onto> {
        let (x, y) = self.locate(position);
        if x.hypot(y) > UNITS / 2.0 {
            return None;
        }
        // A hull takes the place of the one there, wherever it is let go.
        let slot = match dragged {
            Dragged::Hull(_) => None,
            _ => self.shared.session.read(cx).simulation().and_then(|current| pieces::slot_at(current, (x, y))),
        };
        slot.map(Onto::Slot).or(Some(Onto::Hull))
    }

    fn drag_over(&mut self, event: &DragMoveEvent<Dragged>, cx: &mut Context<Self>) {
        let dragged = *event.drag(cx);
        let onto = self.onto(dragged, event.event.position, cx);
        let copy = copies(event.event.modifiers);
        // Another view can have cleared the preview.
        if (onto, copy) != self.over || !self.shared.session.read(cx).is_preview() {
            self.over = (onto, copy);
            self.shared.session.update(cx, |session, cx| dragged.preview(onto, copy, session, cx));
        }
    }

    fn drop(&mut self, dragged: Dragged, window: &Window, cx: &mut Context<Self>) {
        if let Some(onto) = self.onto(dragged, window.mouse_position(), cx) {
            let copy = copies(window.modifiers());
            self.shared.session.update(cx, |session, cx| dragged.drop(onto, copy, session, cx));
        }
        self.over = (None, false);
    }

    fn mouse_move(&mut self, event: &MouseMoveEvent, cx: &mut Context<Self>) {
        // The button can be released outside the window.
        if event.pressed_button != Some(MouseButton::Left) {
            self.drag = None;
        }
        if let Some(before) = self.drag {
            self.drag = Some(event.position);
            self.hull.update(cx, |hull, cx| hull.rotate(event.position - before, cx));
            return;
        }
        self.keyed = false;
        let hover = self.target(event.position, cx);
        if hover != self.hover {
            self.hover = hover;
            cx.notify();
        }
    }

    /// Shows what the keys are on as the pointer would, and gives what they can reach, which is painted.
    fn keys(&mut self, window: &Window, cx: &mut Context<Self>) -> Vec<impl IntoElement + use<>> {
        let focused = self.keys.iter().find(|(_, focus)| focus.is_focused(window)).map(|(&target, _)| target);
        match focused.filter(|_| window.last_input_was_keyboard()) {
            Some(target) => (self.hover, self.keyed) = (Some(target), true),
            None if std::mem::take(&mut self.keyed) => self.hover = None,
            None => {}
        }
        let targets = self.shared.session.read(cx).simulation().map(pieces::targets).unwrap_or_default();
        let unit = self.side / UNITS;
        let keys = targets.into_iter().enumerate().map(|(index, (target, (x, y), size))| {
            let focus = self.keys.entry(target).or_insert_with(|| cx.focus_handle().tab_index(0).tab_stop(true));
            div()
                .id(("wheel-key", index))
                .track_focus(focus)
                .absolute()
                .left(px((UNITS / 2.0 + x - size / 2.0) * unit))
                .top(px((UNITS / 2.0 + y - size / 2.0) * unit))
                .size(px(size * unit))
                // A slot lights up as under the pointer.
                .when(!matches!(target, Target::Slot(_)), |key| key.focus_visible(outline))
                .on_key_down(cx.listener(move |this, event, window, cx| {
                    if steps_back(event) {
                        this.act(target, true, window, cx);
                    }
                }))
                .on_click(cx.listener(move |this, event: &ClickEvent, window, cx| {
                    // Those of the pointer are the wheel's.
                    if matches!(event, ClickEvent::Keyboard(_)) {
                        this.act(target, false, window, cx);
                    }
                }))
        });
        keys.collect()
    }

    fn scroll(&mut self, event: &ScrollEvent, window: &Window, cx: &mut Context<Self>) {
        if self.over_hull(event.position) {
            let delta = event.delta.pixel_delta(window.line_height());
            self.hull.update(cx, |hull, cx| hull.zoom(delta.y, cx));
        }
    }
}

impl Render for Wheel {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let keys = self.keys(window, cx);
        // It was let go elsewhere.
        if self.over.0.is_some() && !cx.has_active_drag() {
            self.over = (None, false);
            let session = self.shared.session.clone();
            cx.defer(move |cx| session.update(cx, |session, cx| session.clear_preview(cx)));
        }
        self.bake(cx);

        // While the window is resized, the pieces of the size before are stretched.
        let scale = self.side / self.shown_pixels as f32;
        let images: Vec<_> = self
            .shown
            .iter()
            .filter_map(|piece| self.baked.get(piece))
            .map(|baked| (baked.bounds, baked.image.clone()))
            .collect();
        let last = self.bounds.clone();
        let pieces = paint(
            move |bounds, _, _| last.set(bounds),
            move |bounds, (), window, _| {
                for (at, image) in images {
                    let place = Bounds {
                        origin: bounds.origin + point(px(at.origin.x * scale), px(at.origin.y * scale)),
                        size: size(px(at.size.width * scale), px(at.size.height * scale)),
                    };
                    let _ = window.paint_image(place, place, Corners::default(), image, 0, false);
                }
            },
        );
        div()
            .id("wheel")
            .relative()
            .flex_none()
            .size(px(self.side))
            .when_some(self.carried(cx), |wheel, dragged| wheel.on_drag(dragged, Dragged::image))
            .on_drag_move(cx.listener(|this, event, _, cx| this.drag_over(event, cx)))
            .on_drop(cx.listener(|this, dragged: &Dragged, window, cx| this.drop(*dragged, window, cx)))
            .on_click(cx.listener(|this, event, window, cx| this.click(event, window, cx)))
            .on_mouse_down(MouseButton::Right, cx.listener(|this, event, _, cx| this.menu(event, cx)))
            .on_mouse_down(MouseButton::Left, cx.listener(|this, event, _, cx| this.mouse_down(event, cx)))
            .on_mouse_up(MouseButton::Left, cx.listener(|this, _, _, _| this.drag = None))
            .on_mouse_move(cx.listener(|this, event, _, cx| this.mouse_move(event, cx)))
            .on_hover(cx.listener(|this, over: &bool, _, cx| {
                if !over && this.hover.take().is_some() {
                    cx.notify();
                }
            }))
            .on_scroll(cx.listener(|this, event, window, cx| this.scroll(event, window, cx)))
            .child(self.hull.clone())
            .child(pieces.absolute().top_0().left_0().size_full())
            .children(keys)
            .child(self.views(cx))
            .children(self.notice(cx))
            .children(self.tooltip(cx))
    }
}

impl Wheel {
    /// What a drag that starts here takes along.
    fn carried(&self, cx: &App) -> Option<Dragged> {
        let Some(Target::Slot(slot)) = self.hover else { return None };
        let content = self.shared.session.read(cx).simulation()?.content(slot)?;
        Some(Dragged::Slot(slot, content.type_id))
    }

    /// Below the hull: why something does not fit, or how to copy what is dragged.
    fn notice(&self, cx: &App) -> Option<impl IntoElement + use<>> {
        let line = div().absolute().w_full().flex().justify_center();
        if let Some(notice) = self.shared.session.read(cx).notice() {
            let text =
                div().px(u(6.0)).rounded(u(4.0)).bg(theme::alpha(0, 0.5)).text_color(rgb(0xd9d9d9)).child(notice);
            return Some(line.top(u(UNITS / 2.0 + 140.0)).child(text));
        }
        let moves = matches!(self.over.0, Some(Onto::Slot(_))) && self.hover.is_some();
        moves.then(|| {
            let key = if cfg!(target_os = "macos") { "Option" } else { "Ctrl" };
            let text = div().text_size(u(11.0)).text_color(rgb(0xcdcdcd)).child(format!("hold {key} to copy"));
            line.top(u(UNITS / 2.0 + 142.0)).child(text)
        })
    }

    fn tooltip(&self, cx: &App) -> Option<AnyElement> {
        if self.shared.overlays.read(cx).is_open() {
            return None;
        }
        let session = self.shared.session.read(cx);
        let target = self.hover.filter(|_| !cx.has_active_drag() && !session.is_preview())?;
        let current = session.simulation()?;
        let name = |type_id: i32| SharedString::from(current.game().type_name(type_id).unwrap_or("Unknown").to_owned());
        let content = match target {
            Target::Slot(slot) => slot::tooltip(current, slot)?,
            Target::Action(slot, action) => {
                let content = current.content(slot)?;
                div().child(match action {
                    Action::RemoveCharge => "Remove Charge".into(),
                    Action::Unfit => "Unfit Module".into(),
                    Action::ChargeInfo | Action::Info => "Show Info".into(),
                    Action::Power => slot::power_label(content.state).into(),
                    Action::Module => name(content.type_id),
                })
            }
            Target::Mode(mode) => div().child(name(mode)),
        };
        let ((x, y), below) = pieces::tooltip_place(current, target);
        let content = bubble(content.into_any_element());
        let anchor = if below { Anchor::TopCenter } else { Anchor::BottomCenter };
        let content = anchored().anchor(anchor).snap_to_window_with_margin(px(4.0)).child(content);
        let place = div().absolute().left(u(x + UNITS / 2.0)).top(u(y + UNITS / 2.0));
        Some(place.child(deferred(content).with_priority(1)).into_any_element())
    }

    /// Chooses between the picture of the hull and the hull in 3D.
    fn views(&self, cx: &Context<Self>) -> impl IntoElement + use<> {
        let unit = self.side / UNITS;
        let hull = self.hull.read(cx);
        let view = |id: &'static str, label: &'static str, rotates: bool| {
            let shown = hull.rotates() == rotates;
            div()
                .id(id)
                .px(px(8.0 * unit))
                .rounded(px(10.0 * unit))
                .text_color(gpui::rgb(if shown { theme::TEXT } else { theme::MUTED }))
                .when(shown, |view| view.bg(theme::alpha(theme::BUTTON_ACTIVE_EDGE, 0.45)))
                .cursor_pointer()
                .reach()
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.hull.update(cx, |hull, cx| hull.set_rotates(rotates, cx));
                    cx.notify();
                }))
                .child(label)
        };
        div().absolute().top(px(456.0 * unit)).w_full().flex().justify_center().when(hull.has_model(), |place| {
            place.child(
                div()
                    .flex()
                    .text_size(px(11.0 * unit))
                    .line_height(px(20.0 * unit))
                    .rounded(px(10.0 * unit))
                    .bg(theme::alpha(0, 0.5))
                    // A press here does not rotate the hull.
                    .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                    .child(view("2d", "2D", false))
                    .child(view("3d", "3D", true)),
            )
        })
    }

    #[cfg(test)]
    pub fn is_ready(&self, cx: &gpui::App) -> bool {
        self.baking.is_none() && !self.shown.is_empty() && self.hull.read(cx).is_ready()
    }

    #[cfg(test)]
    pub fn rotates(&self, cx: &gpui::App) -> bool {
        self.hull.read(cx).rotates()
    }

    /// In the window, of a place in EVE's pixels from the middle of the wheel.
    #[cfg(test)]
    pub fn position(&self, (x, y): (f32, f32)) -> Point<Pixels> {
        self.bounds.get().center() + point(px(x), px(y)) * (self.side / UNITS)
    }
}

/// Where the angle is at a distance from the middle; 0 is up, and it goes clockwise.
pub fn polar(degrees: f32, radius: f32) -> (f32, f32) {
    let (sin, cos) = degrees.to_radians().sin_cos();
    (radius * sin, -radius * cos)
}
