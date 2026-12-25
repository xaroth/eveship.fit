mod canvas;
mod hull;
mod pieces;

use std::cell::Cell;
use std::collections::HashMap;
use std::rc::Rc;
use std::sync::Arc;

use assets::Assets;
use gpui::{
    Bounds, Context, Corners, Entity, IntoElement, MouseButton, MouseDownEvent, MouseMoveEvent, Pixels, Point,
    RenderImage, ScrollEvent, Task, Window, canvas as paint, div, point, prelude::*, px, size,
};
use rayon::prelude::*;

use crate::{session::Session, textures::Textures, theme};
use hull::Hull;
use pieces::{Piece, Target};

/// The wheel is laid out in EVE's pixels, of which it is this many wide.
const UNITS: f32 = 572.0;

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
    session: Entity<Session>,
    textures: Arc<Textures>,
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
    /// Where the pointer was, while it rotates the hull.
    drag: Option<Point<Pixels>>,
    /// Where the wheel was last drawn.
    bounds: Rc<Cell<Bounds<Pixels>>>,
}

impl Wheel {
    pub fn new(session: Entity<Session>, assets: Arc<Assets>, textures: Arc<Textures>, cx: &mut Context<Self>) -> Self {
        cx.observe(&session, |_, _, cx| cx.notify()).detach();
        Self {
            hull: cx.new(|cx| Hull::new(session.clone(), assets, cx)),
            session,
            textures,
            side: 1.0,
            pixels: 1,
            shown: Vec::new(),
            shown_pixels: 1,
            baked: HashMap::new(),
            baking: None,
            hover: None,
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
        let Some(simulation) = self.session.read(cx).simulation() else { return };
        // Looks again when it is done.
        if self.baking.is_some() {
            return;
        }
        let wanted = pieces::of(simulation, self.hover);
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
        let textures = self.textures.clone();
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

    fn target(&self, position: Point<Pixels>, cx: &Context<Self>) -> Option<Target> {
        let simulation = self.session.read(cx).simulation()?;
        pieces::hit(simulation, self.locate(position))
    }

    fn over_hull(&self, position: Point<Pixels>) -> bool {
        let (x, y) = self.locate(position);
        x.hypot(y) < pieces::INNER_RADIUS
    }

    fn mouse_down(&mut self, event: &MouseDownEvent, cx: &mut Context<Self>) {
        match self.target(event.position, cx) {
            Some(Target::Slot(rack, index)) => {
                self.session.update(cx, |session, cx| session.cycle_state(rack, index, event.modifiers.shift, cx));
            }
            Some(Target::Mode(mode)) => self.session.update(cx, |session, cx| session.set_mode(mode, cx)),
            None if self.over_hull(event.position) => self.drag = Some(event.position),
            None => {}
        }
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
        let hover = self.target(event.position, cx);
        if hover != self.hover {
            self.hover = hover;
            cx.notify();
        }
    }

    fn scroll(&mut self, event: &ScrollEvent, window: &Window, cx: &mut Context<Self>) {
        if self.over_hull(event.position) {
            let delta = event.delta.pixel_delta(window.line_height());
            self.hull.update(cx, |hull, cx| hull.zoom(delta.y, cx));
        }
    }
}

impl Render for Wheel {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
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
            .when(self.hover.is_some(), |wheel| wheel.cursor_pointer())
            .on_mouse_down(MouseButton::Left, cx.listener(|this, event, _, cx| this.mouse_down(event, cx)))
            .on_mouse_up(MouseButton::Left, cx.listener(|this, _, _, _| this.drag = None))
            .on_mouse_move(cx.listener(|this, event, _, cx| this.mouse_move(event, cx)))
            .on_scroll(cx.listener(|this, event, window, cx| this.scroll(event, window, cx)))
            .child(self.hull.clone())
            .child(pieces.absolute().top_0().left_0().size_full())
            .child(self.views(cx))
    }
}

impl Wheel {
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
fn polar(degrees: f32, radius: f32) -> (f32, f32) {
    let (sin, cos) = degrees.to_radians().sin_cos();
    (radius * sin, -radius * cos)
}
