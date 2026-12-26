//! The squadrons launched by kind, and EVE's row of fighter tubes, above the list of the fighter bay.

use std::cell::Cell;
use std::rc::Rc;
use std::sync::Arc;

use fitting::{FighterKind, Simulation, Slot, Squadron};
use gpui::{
    Bounds, Context, Corners, DragMoveEvent, FontWeight, IntoElement, MouseButton, MouseDownEvent, PathBuilder, Pixels,
    Point, RenderImage, Window, canvas, div, img, point, prelude::*, px, rgb,
};

use super::{
    dragged::{Dragged, Onto, copies},
    lines,
};
use crate::{
    layout::Shared,
    textures::{Paint, Source, Textures, render_image},
    theme,
    ui::{Entry, Reach, outline, texture, tip, tip_with, u},
};

/// EVE draws five, those the ship does not have faded.
const TUBES: u8 = 5;
const WIDTH: f32 = 86.0;
const HEIGHT: f32 = 116.0;
const GAP: f32 = 2.0;
/// Of the picture and ring.
const SQUADRON: f32 = 86.0;

const KINDS: [(FighterKind, &str, &str); 3] = [
    (FighterKind::Light, "classes/carrierbay/iconfighterlight", "Light Fighters"),
    (FighterKind::Support, "classes/carrierbay/iconfightermedium", "Support Fighters"),
    (FighterKind::Heavy, "classes/carrierbay/iconfighterheavy", "Heavy Fighters"),
];

/// By `fighterSquadronRole`.
fn role_icon(role: i32) -> Option<&'static str> {
    Some(match role {
        1 => "classes/shipui/fighters/roleicon_interceptor",
        2 => "classes/shipui/fighters/roleicon_general",
        3 => "classes/shipui/fighters/roleicon_support",
        4 => "classes/shipui/fighters/roleicon_anticapital",
        5 => "classes/shipui/fighters/roleicon_bomber",
        _ => return None,
    })
}

pub struct Fighters {
    shared: Shared,
    /// Where the row of tubes is.
    row: Rc<Cell<Bounds<Pixels>>>,
    /// The tube something is dragged over, and whether it is copied.
    over: Option<(u8, bool)>,
    /// The border of a tube, with what it was made from.
    frame: Option<(Arc<Textures>, Arc<RenderImage>)>,
}

impl Fighters {
    pub fn new(shared: Shared, cx: &mut Context<Self>) -> Self {
        cx.observe(&shared.session, |_, _, cx| cx.notify()).detach();
        Self { shared, row: Rc::default(), over: None, frame: None }
    }

    /// Whether a drop there is one on the tubes.
    pub fn covers(&self, position: Point<Pixels>) -> bool {
        self.row.get().contains(&position)
    }

    fn drag_over(&mut self, event: &DragMoveEvent<Dragged>, cx: &mut Context<Self>) {
        let at = event.event.position;
        if !event.bounds.contains(&at) {
            self.over = None;
            return;
        }
        let tubes = self.shared.session.read(cx).simulation().map_or(0, Simulation::tubes).max(TUBES);
        let from = f32::from(at.x - event.bounds.left()) / f32::from(event.bounds.size.width);
        let tube = ((from * f32::from(tubes)) as u8).min(tubes - 1);
        let over = Some((tube, copies(event.event.modifiers)));
        // Another view can have cleared the preview.
        if over != self.over || !self.shared.session.read(cx).is_preview() {
            self.over = over;
            let dragged = *event.drag(cx);
            let onto = Some(Onto::Slot(Slot::FighterTube(tube)));
            let copy = copies(event.event.modifiers);
            self.shared.session.update(cx, |session, cx| dragged.preview(onto, copy, session, cx));
        }
    }

    fn edit(&mut self, change: impl FnOnce(&Simulation) -> Option<fitting::Fit>, cx: &mut Context<Self>) {
        self.shared.session.update(cx, |session, cx| session.edit(change, cx));
    }

    fn menu(&mut self, index: u8, event: &MouseDownEvent, cx: &mut Context<Self>) {
        let session = self.shared.session.clone();
        let unload = Entry::new("Unload to Fighter Bay", move |_, cx| {
            session.update(cx, |session, cx| session.edit(|current| current.with_unloaded(index), cx));
        });
        self.shared.overlays.update(cx, |overlays, cx| overlays.open_menu(event.position, vec![unload], cx));
    }

    /// The texture of a tube's border, for `nine_slice`.
    fn frame(&mut self, cx: &mut Context<Self>) -> Option<Arc<RenderImage>> {
        let textures = self.shared.session.read(cx).data()?.textures.clone();
        if let Some((from, image)) = &self.frame {
            if Arc::ptr_eq(from, &textures) {
                return Some(image.clone());
            }
            cx.drop_image(image.clone(), None);
        }
        let mut frame = (*textures.ui("classes/carrierbay/simulatetube3")).clone();
        for pixel in frame.pixels_mut() {
            pixel.0.swap(0, 2);
        }
        let image = render_image(frame.width(), frame.height(), frame.into_raw());
        self.frame = Some((textures, image.clone()));
        Some(image)
    }

    fn tube(
        &self,
        index: u8,
        (current, shown): (&Simulation, &Simulation),
        frame: Option<Arc<RenderImage>>,
        cx: &Context<Self>,
    ) -> impl IntoElement + use<> {
        let available = index < shown.tubes();
        let squadron = shown.squadron(index);
        let preview = squadron != current.squadron(index);
        let key = usize::from(index);
        let square = || div().absolute().left_0().top_0().size(u(SQUADRON));
        let flag = div()
            .absolute()
            .left(u(2.0))
            .top(u(2.0))
            .size(u(14.0))
            .child(
                div()
                    .absolute()
                    .inset_0()
                    .opacity(0.35)
                    .child(texture("classes/shipui/fighters/squadnumberflag", 14.0)),
            )
            .child(
                div()
                    .relative()
                    .size_full()
                    .flex()
                    .items_center()
                    .justify_center()
                    .text_size(u(11.0))
                    .line_height(u(11.0))
                    .child(format!("{}", index + 1)),
            );
        let mut tube = div()
            .id(("tube", key))
            .relative()
            .flex_none()
            .w(u(WIDTH))
            .h(u(HEIGHT))
            .text_color(rgb(theme::MUTED))
            .when(!available, |tube| tube.opacity(0.4))
            .children(frame.map(nine_slice))
            .when(available, |tube| {
                tube.child(div().absolute().inset_0().hover(|style| style.bg(theme::alpha(0xffffff, 0.04))))
            })
            .on_drop(cx.listener(move |this, dragged: &Dragged, window, cx| {
                this.over = None;
                if !matches!(dragged, Dragged::Hull(_)) {
                    let onto = Onto::Slot(Slot::FighterTube(index));
                    let (dragged, copy) = (*dragged, copies(window.modifiers()));
                    this.shared.session.update(cx, |session, cx| dragged.drop(onto, copy, session, cx));
                }
            }));

        tube = match squadron {
            Some(squadron) => tube.child(self.squadron(index, squadron, preview, cx)),
            None => tube.child(
                square()
                    .id(("empty", key))
                    .child(texture("classes/shipui/fighters/fighteritemempty_up", SQUADRON))
                    .when(available, |empty| {
                        empty.reach().cursor_pointer().on_click(cx.listener(|this, _, _, cx| {
                            this.shared.session.update(cx, |session, cx| session.browse(Slot::FighterBay, cx));
                        }))
                    }),
            ),
        };
        tube = tube.child(flag.text_color(rgb(theme::TEXT)));
        if available {
            let label = if squadron.is_some() { "Simulated" } else { "Open" };
            tube = tube.child(div().absolute().left_0().right_0().top(u(79.0)).flex().justify_center().child(label));
        }
        let Some(Squadron { quantity, size, .. }) = squadron.filter(|_| !preview) else { return tube };
        let step = |id: &'static str, label: &'static str, to: Option<u32>| {
            div()
                .id((id, key))
                .w(u(12.0))
                .flex()
                .justify_center()
                .text_size(u(15.0))
                .line_height(u(15.0))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(rgb(theme::TEXT))
                .opacity(if to.is_some() { 0.8 } else { 0.3 })
                .when_some(to, |step, to| {
                    step.tab_index(0)
                        .focus_visible(|style| outline(style).opacity(1.0))
                        .hover(|style| style.opacity(1.0))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.edit(move |current| current.with_squadron_size(index, to), cx);
                        }))
                })
                .child(label)
        };
        let resize = div()
            .absolute()
            .left_0()
            .right_0()
            .top(u(96.0))
            .flex()
            .justify_center()
            .gap(u(8.0))
            .child(step("fewer-fighters", "\u{2212}", Some(quantity.saturating_sub(1))))
            .child(step("more-fighters", "+", (quantity < size).then_some(quantity + 1)));
        let remove = div()
            .id(("remove-squadron", key))
            .tab_index(0)
            .focus_visible(|style| outline(style).opacity(1.0))
            .absolute()
            .right(u(4.0))
            .top(u(3.0))
            .opacity(0.8)
            .hover(|style| style.opacity(1.0))
            .on_click(cx.listener(move |this, _, _, cx| {
                this.edit(move |current| current.without(Slot::FighterTube(index)), cx);
            }))
            .child(texture("eveicon/system_icons/close_16px", 14.0));
        tube.child(resize)
            .child(remove)
            .on_mouse_down(MouseButton::Right, cx.listener(move |this, event, _, cx| this.menu(index, event, cx)))
            .on_drag(Dragged::Slot(Slot::FighterTube(index), squadron.map_or(0, |one| one.type_id)), Dragged::image)
    }

    fn squadron(
        &self,
        index: u8,
        Squadron { type_id, quantity, size, role }: Squadron,
        preview: bool,
        cx: &Context<Self>,
    ) -> impl IntoElement + use<> {
        let textures = self.shared.session.read(cx).data().map(|data| data.textures.clone());
        let layer = || div().absolute().left_0().top_0();
        let picture = textures.map(|textures| {
            // Cooler than what is launched.
            let paint = if preview { Paint::Multiply(0xb3e6ff) } else { Paint::Plain };
            img(textures.icon(Source::Type(type_id), paint, 108)).size_full().rounded_full()
        });
        let body = div()
            .relative()
            .size(u(SQUADRON))
            .child(layer().child(texture("classes/shipui/fighters/fighteritemunderlay", SQUADRON)))
            .child(layer().left(u(16.0)).top(u(16.0)).size(u(54.0)).children(picture))
            .child(layer().child(ring(quantity, size)))
            .child(layer().child(texture("classes/shipui/fighters/fighteritemoverlay", SQUADRON)))
            .children(
                role.and_then(role_icon).map(|name| layer().left(u(35.0)).top(u(52.0)).child(texture(name, 16.0))),
            );
        let session = self.shared.session.clone();
        let content = move |_: &mut Window, cx: &mut gpui::App| {
            let squadron = session.read(cx).simulation().and_then(|current| lines::squadron(current, index));
            squadron.unwrap_or_else(div).into_any_element()
        };
        let place = div().absolute().left_0().top_0();
        if preview { place.child(body) } else { place.child(tip_with(("squadron", usize::from(index)), content, body)) }
    }
}

/// One arc per fighter of a full squadron, lit for those in it.
fn ring(quantity: u32, size: u32) -> impl IntoElement {
    const RADIUS: f32 = 30.5;
    const FROM: f32 = 225.0;
    const SWEEP: f32 = 270.0;
    const GAP: f32 = 4.0;
    canvas(
        |_, _, _| (),
        move |bounds, (), window, _| {
            let unit = f32::from(window.rem_size());
            let step = SWEEP / size.max(1) as f32;
            // Degrees counter-clockwise from the right.
            let at = |angle: f32| {
                let (sin, cos) = angle.to_radians().sin_cos();
                bounds.center() + point(px(cos * RADIUS * unit), px(-sin * RADIUS * unit))
            };
            let radii = point(px(RADIUS * unit), px(RADIUS * unit));
            for index in 0..size {
                let from = FROM - index as f32 * step - GAP / 2.0;
                let mut path = PathBuilder::stroke(px(4.5 * unit));
                path.move_to(at(from));
                path.arc_to(radii, px(0.0), false, true, at(from - step + GAP));
                if let Ok(path) = path.build() {
                    window.paint_path(path, rgb(if index < quantity { 0x78bf42 } else { 0x070707 }));
                }
            }
        },
    )
    .size(u(SQUADRON))
}

/// As CSS's `border-image` of 6 with `fill`: the corners keep their size, and the rest stretches.
fn nine_slice(image: Arc<RenderImage>) -> impl IntoElement {
    const SLICE: f32 = 6.0;
    canvas(
        |_, _, _| (),
        move |bounds, (), window, _| {
            let unit = f32::from(window.rem_size());
            let edge = px(SLICE * unit);
            let source = image.size(0);
            // Of a side: where each part starts and ends, on the screen and in the image.
            let parts = |start: Pixels, length: Pixels, pixels: i32| {
                let (end, all) = (start + length, pixels as f32);
                [
                    (start, start + edge, 0.0, SLICE / all),
                    (start + edge, end - edge, SLICE / all, 1.0 - SLICE / all),
                    (end - edge, end, 1.0 - SLICE / all, 1.0),
                ]
            };
            for (top, bottom, from_y, to_y) in parts(bounds.top(), bounds.size.height, source.height.0) {
                for (left, right, from_x, to_x) in parts(bounds.left(), bounds.size.width, source.width.0) {
                    let part = Bounds::from_corners(point(left, top), point(right, bottom));
                    let width = part.size.width / (to_x - from_x);
                    let height = part.size.height / (to_y - from_y);
                    let whole = Bounds {
                        origin: point(left - width * from_x, top - height * from_y),
                        size: gpui::size(width, height),
                    };
                    let _ = window.paint_image(part, whole, Corners::default(), image.clone(), 0, false);
                }
            }
        },
    )
    .absolute()
    .size_full()
}

impl Render for Fighters {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let frame = self.frame(cx);
        let session = self.shared.session.read(cx);
        let (Some(current), Some(shown)) = (session.simulation(), session.shown()) else { return div() };
        let kinds = KINDS.into_iter().filter_map(|(kind, name, label)| {
            let usage = shown.tubes_of(kind);
            let count = div().flex().items_center().gap(u(2.0)).child(texture(name, 16.0));
            (usage.total > 0.0).then(|| tip(label, label, count.child(format!(":{}/{}", usage.used, usage.total))))
        });
        let tubes = (0..shown.tubes().max(TUBES)).map(|index| self.tube(index, (current, shown), frame.clone(), cx));
        let row = self.row.clone();
        div()
            .flex()
            .flex_col()
            .gap(u(10.0))
            .child(div().flex().gap(u(22.0)).min_h(u(16.0)).pl(u(4.0)).children(kinds))
            .child(
                div()
                    .id("tubes")
                    .relative()
                    .flex()
                    .gap(u(GAP))
                    .on_drag_move(cx.listener(|this, event, _, cx| this.drag_over(event, cx)))
                    // Between the tubes is not the bay.
                    .on_drop(|_: &Dragged, _, _| {})
                    .child(canvas(move |bounds, _, _| row.set(bounds), |_, (), _, _| {}).absolute().size_full())
                    .children(tubes),
            )
    }
}
