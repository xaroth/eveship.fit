//! The layout that looks like EVE's fitting window, as the website has it.

pub mod arrange;
mod augmentations;
mod bay;
mod bonuses;
pub mod browser;
mod corners;
mod dragged;
mod fighters;
mod info;
mod lines;
mod mutate;
mod price;
mod profiles;
mod save;
mod services;
mod slot;
mod statistics;
mod wheel;

use std::time::Duration;

use gpui::{
    Anchor, AnyElement, App, Context, Div, Entity, IntoElement, Subscription, Task, Window, anchored, deferred, div,
    prelude::*, px, relative, rgb,
};

use crate::{
    data::Loading,
    layout::Shared,
    placement::{self, Span},
    session::{Mutate, ShowInfo, Switched},
    tabs::row,
    theme,
    ui::{Reach, bubble, set_scales, sized, texture, u},
};
use arrange::{Arrangement, CENTRE, Panel, Shown};
use augmentations::Augmentations;
use browser::Browser;
use corners::Corners;
use services::Services;
use statistics::Statistics;
use wheel::Wheel;

/// Where the wheel is in the centre block, in EVE's pixels.
const WHEEL: (f32, f32) = (60.0, 29.0);
/// For the window to follow a panel; some platforms do not say when it does.
const RESIZE_TIME: Duration = Duration::from_millis(200);

pub struct Ingame {
    shared: Shared,
    browser: Entity<Browser>,
    wheel: Entity<Wheel>,
    augmentations: Entity<Augmentations>,
    corners: Entity<Corners>,
    services: Entity<Services>,
    statistics: Entity<Statistics>,
    /// The window to mutate in.
    mutate: Option<(Entity<mutate::Card>, Subscription)>,
    info: Option<(Entity<info::Card>, Subscription)>,
    shown: Shown,
    /// The panel to show or hide once the window is resized for it.
    pending: Option<(Panel, Task<()>)>,
}

/// The smallest window, which has only the centre, and the tabs above it.
pub const MIN_SIZE: (f32, f32) = (0.6 * CENTRE.0, 0.6 * (CENTRE.1 + row::HEIGHT));

impl Ingame {
    pub fn new(shared: Shared, window: &mut Window, cx: &mut Context<Self>) -> Self {
        cx.observe(&shared.session, |_, _, cx| cx.notify()).detach();
        cx.observe(&shared.loading, |_, _, cx| cx.notify()).detach();
        let opens = |this: &mut Self, _: &_, asked: &Mutate, window: &mut Window, cx: &mut Context<Self>| {
            this.open_mutate(*asked, window, cx);
        };
        cx.subscribe_in(&shared.session, window, opens).detach();
        let opens = |this: &mut Self, _: &_, asked: &ShowInfo, window: &mut Window, cx: &mut Context<Self>| {
            this.open_info(*asked, window, cx);
        };
        cx.subscribe_in(&shared.session, window, opens).detach();
        cx.subscribe_in(&shared.session, window, |this, _, Switched, window, cx| {
            this.close_mutate(window, cx);
            this.close_info(window, cx);
        })
        .detach();
        cx.observe_window_bounds(window, |this, _, cx| this.toggle_pending(cx)).detach();
        Self {
            browser: cx.new(|cx| Browser::new(shared.clone(), window, cx)),
            wheel: cx.new(|cx| Wheel::new(shared.clone(), cx)),
            augmentations: cx.new(|cx| Augmentations::new(shared.clone(), cx)),
            corners: cx.new(|cx| Corners::new(shared.clone(), cx)),
            services: cx.new(|cx| Services::new(shared.clone(), cx)),
            statistics: cx.new(|cx| Statistics::new(shared.clone(), cx)),
            shared,
            mutate: None,
            info: None,
            shown: Shown { browser: true, statistics: true },
            pending: None,
        }
    }

    /// Shows or hides a panel, and makes the window as much wider or narrower, where it can.
    fn toggle(&mut self, panel: Panel, window: &mut Window, cx: &mut Context<Self>) {
        if self.pending.is_some() {
            return;
        }
        let mut follows = false;
        if !window.is_maximized() && !window.is_fullscreen() {
            let arrangement = *cx.global::<Arrangement>();
            let display = window.display(cx).map(|display| display.visible_bounds());
            let display = display.map(|bounds| Span { x: bounds.origin.x.into(), width: bounds.size.width.into() });
            follows = placement::place(window, cx, move |span| arrangement.resized(span, panel, display));
        }
        // Not before the window has its size, as the centre would jump.
        let timer = cx.spawn(async move |this, cx| {
            cx.background_executor().timer(RESIZE_TIME).await;
            let _ = this.update(cx, |this, cx| this.toggle_pending(cx));
        });
        self.pending = Some((panel, timer));
        if !follows {
            self.toggle_pending(cx);
        }
    }

    fn toggle_pending(&mut self, cx: &mut Context<Self>) {
        if let Some((panel, _)) = self.pending.take() {
            self.shown.toggle(panel);
            cx.notify();
        }
    }

    fn open_mutate(&mut self, asked: Mutate, window: &mut Window, cx: &mut Context<Self>) {
        self.close_info(window, cx);
        self.close_mutate(window, cx);
        let card = cx.new(|cx| mutate::Card::new(self.shared.clone(), asked, window, cx));
        let closed =
            cx.subscribe_in(&card, window, |this, _, mutate::Closed, window, cx| this.close_mutate(window, cx));
        self.mutate = Some((card, closed));
        cx.notify();
    }

    fn close_mutate(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some((card, _)) = self.mutate.take() {
            card.update(cx, |card, cx| card.close(window, cx));
            cx.notify();
        }
    }

    fn open_info(&mut self, asked: ShowInfo, window: &mut Window, cx: &mut Context<Self>) {
        self.close_mutate(window, cx);
        self.close_info(window, cx);
        let card = cx.new(|cx| info::Card::new(self.shared.clone(), asked, window, cx));
        let closed = cx.subscribe_in(&card, window, |this, _, info::Closed, window, cx| this.close_info(window, cx));
        self.info = Some((card, closed));
        cx.notify();
    }

    fn close_info(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some((card, _)) = self.info.take() {
            card.update(cx, |card, cx| card.close(window, cx));
            cx.notify();
        }
    }

    #[cfg(test)]
    pub fn informing<'a>(&self, cx: &'a gpui::App) -> Option<&'a info::Card> {
        self.info.as_ref().map(|(card, _)| card.read(cx))
    }

    #[cfg(test)]
    pub fn mutating(&self) -> bool {
        self.mutate.is_some()
    }

    #[cfg(test)]
    pub fn wheel(&self) -> &Entity<Wheel> {
        &self.wheel
    }

    #[cfg(test)]
    pub fn browser(&self) -> &Entity<Browser> {
        &self.browser
    }

    /// The tabs at the sides of the wheel, which show and hide the panels.
    fn panel_tab(
        &self,
        (id, icon, size): (&'static str, &'static str, f32),
        panel: Panel,
        cx: &Context<Self>,
    ) -> gpui::Stateful<gpui::Div> {
        let (background, edge) = if self.shown.has(panel) {
            (theme::BUTTON_ACTIVE, theme::BUTTON_ACTIVE_EDGE)
        } else {
            (theme::BUTTON, theme::BUTTON_EDGE)
        };
        div()
            .id(id)
            .reach()
            .absolute()
            .h(u(39.0))
            .flex()
            .items_center()
            .justify_center()
            .bg(rgb(background))
            .border_1()
            .border_color(rgb(edge))
            .hover(|style| style.bg(rgb(theme::BUTTON_ACTIVE)))
            .on_click(cx.listener(move |this, _, window, cx| this.toggle(panel, window, cx)))
            .child(texture(icon, size))
    }

    /// What the middle of the wheel says while there is no ship in it.
    fn middle(&self, cx: &Context<Self>) -> Option<impl IntoElement + use<>> {
        let session = self.shared.session.read(cx);
        if session.simulation().is_some() {
            return None;
        }
        let (text, progress) = if session.data().is_some() {
            ("To start, drag a hull here from the left,\nor right-click it and pick Simulate Ship.".into(), None)
        } else {
            self.shared.loading.read(cx).describe()
        };
        let bar = progress.map(|share| {
            div()
                .w(u(240.0))
                .h(u(4.0))
                .bg(rgb(theme::RESISTANCE))
                .child(div().h_full().w(relative(share)).bg(rgb(theme::BUTTON_ACTIVE_EDGE)))
        });
        let place = div()
            .absolute()
            .left(u(WHEEL.0 + wheel::UNITS / 2.0 - 180.0))
            .top(u(WHEEL.1))
            .w(u(360.0))
            .h(u(wheel::UNITS))
            .flex()
            .flex_col()
            .items_center()
            .justify_center()
            .gap(u(12.0))
            .text_center()
            .text_color(rgb(theme::MUTED));
        Some(place.child(text).children(bar))
    }

    /// Newer data on its way, while the app works with what it has.
    fn updating(&self, cx: &Context<Self>) -> Option<impl IntoElement + use<>> {
        self.shared.session.read(cx).data()?;
        let Loading::Downloading(_) = self.shared.loading.read(cx) else { return None };
        let (text, share) = self.shared.loading.read(cx).describe();
        let share = share?;
        Some(
            div()
                .absolute()
                .left_0()
                .bottom_0()
                .w_full()
                .h(u(2.0))
                .child(div().h_full().w(relative(share)).bg(rgb(theme::BUTTON_ACTIVE_EDGE)))
                .child(
                    div()
                        .absolute()
                        .left(u(15.0))
                        .bottom(u(3.0))
                        .text_size(u(9.0))
                        .text_color(rgb(theme::MUTED))
                        .child(text),
                ),
        )
    }
}

/// Takes the place of the wheel while its textures are not there yet.
fn plain_wheel() -> impl IntoElement {
    let ring = |radius: f32, colour: u32| {
        let start = wheel::UNITS / 2.0 - radius;
        let circle = div().absolute().left(u(start)).top(u(start)).size(u(2.0 * radius)).rounded_full();
        circle.bg(rgb(colour)).border_1().border_color(rgb(theme::BORDER))
    };
    let place = div().absolute().left(u(WHEEL.0)).top(u(WHEEL.1));
    place.child(ring(288.0, theme::HISTORY)).child(ring(268.0, theme::BACKGROUND)).child(ring(208.0, theme::SURFACE))
}

/// A tooltip above a place in the centre block, for what is painted and so has no element.
fn tooltip_at((x, y): (f32, f32), content: Div, cx: &App) -> AnyElement {
    let bubble = bubble(content.into_any_element(), cx);
    let anchored = anchored().anchor(Anchor::BottomCenter).snap_to_window_with_margin(px(4.0)).child(bubble);
    div().absolute().left(u(x)).top(u(y)).child(deferred(anchored).with_priority(1)).into_any_element()
}

impl Render for Ingame {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let arrangement = Arrangement::new(window.viewport_size(), row::HEIGHT, self.shown);
        cx.set_global(arrangement);
        set_scales(window, cx, arrangement.panel, arrangement.centre);
        let side = wheel::UNITS * arrangement.centre;
        let scale = window.scale_factor();
        self.wheel.update(cx, |wheel, cx| wheel.resize(side, scale, cx));

        let session = self.shared.session.read(cx);
        let (has_data, has_fit) = (session.data().is_some(), session.simulation().is_some());
        let browser_tab = ("item-browser", "classes/fitting/tabhardware", 40.0);
        let statistics_tab = ("statistics-tab", "eveicon/system_icons/list_view_16px", 20.0);
        let origin = arrangement.origin();
        let centre = div()
            .absolute()
            .left(origin.x)
            .top(origin.y)
            .w(u(CENTRE.0))
            .h(u(CENTRE.1))
            .when(!has_data, |centre| centre.child(plain_wheel()))
            .child(div().absolute().left(u(WHEEL.0)).top(u(WHEEL.1)).child(self.wheel.clone()))
            .when(has_fit, |centre| centre.child(self.augmentations.clone()).child(self.corners.clone()))
            .child(div().absolute().left(u(156.0)).bottom(u(38.0)).child(self.services.clone()))
            .children(self.middle(cx))
            .child(
                self.panel_tab(browser_tab, Panel::Browser, cx).left(u(8.0)).top(u(154.0)).w(u(45.0)).rounded_r(u(5.0)),
            )
            .child(
                self.panel_tab(statistics_tab, Panel::Statistics, cx)
                    .left(u(639.0))
                    .top(u(196.0))
                    .w(u(42.0))
                    .rounded_l(u(5.0)),
            );
        div()
            .relative()
            .size_full()
            .bg(theme::alpha(0x16191c, 0.6))
            .child(sized(px(arrangement.centre), centre))
            .when(self.shown.browser, |window| {
                let (left, top, width, bottom) = arrange::browser_place();
                let place = div().absolute().left(u(left)).top(u(top)).bottom(u(bottom)).w(u(width));
                // First for the keys, as on the website, and the statistics last.
                window.child(place.tab_group().tab_index(-1).child(self.browser.clone()))
            })
            .when(self.shown.statistics, |window| {
                let place = div().absolute().right_0().top(u(arrange::TOP)).bottom(u(16.0)).w(u(statistics::WIDTH));
                window.child(place.tab_group().tab_index(1).child(self.statistics.clone()))
            })
            .children(self.updating(cx))
            .children(self.mutate.as_ref().map(|(card, _)| card.clone()))
            .children(self.info.as_ref().map(|(card, _)| card.clone()))
    }
}
