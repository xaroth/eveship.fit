//! The layout that looks like EVE's fitting window.

mod statistics;
mod wheel;

use std::sync::Arc;

use assets::Assets;
use fitting::Simulation;
use fitting::format::{Rounding, number};
use gpui::{Context, Div, Entity, IntoElement, SharedString, Stateful, Window, div, prelude::*, px, relative, rgb};

use crate::{root::Paste, session::Session, textures::Textures, theme};
use statistics::Statistics;
use wheel::Wheel;

const HEADER: f32 = 40.0;
const PADDING: f32 = 12.0;

pub struct Ingame {
    session: Entity<Session>,
    wheel: Entity<Wheel>,
    statistics: Entity<Statistics>,
}

impl Ingame {
    pub fn new(session: Entity<Session>, assets: Arc<Assets>, cx: &mut Context<Self>) -> Self {
        cx.observe(&session, |_, _, cx| cx.notify()).detach();
        let textures = Arc::new(Textures::new(assets.clone()));
        Self {
            wheel: cx.new(|cx| Wheel::new(session.clone(), assets.clone(), textures, cx)),
            statistics: cx.new(|cx| Statistics::new(session.clone(), assets, cx)),
            session,
        }
    }

    #[cfg(test)]
    pub fn parts(&self) -> (&Entity<Session>, &Entity<Wheel>) {
        (&self.session, &self.wheel)
    }

    fn header(&self, cx: &Context<Self>) -> impl IntoElement {
        let session = self.session.read(cx);
        let example = cx.listener(|this, _, _, cx| this.session.update(cx, |session, cx| session.open_example(cx)));
        div()
            .h(px(HEADER))
            .flex_none()
            .flex()
            .items_center()
            .gap_3()
            .px(px(PADDING))
            .border_b_1()
            .border_color(rgb(theme::BORDER))
            .children(session.simulation().map(title))
            .child(div().flex_1())
            .children(session.error().map(|error| div().text_color(rgb(theme::BAD)).child(error)))
            .child(button("example", "Example").on_click(example))
            .child(button("paste", "Paste fit").on_click(|_, window, cx| window.dispatch_action(Box::new(Paste), cx)))
    }
}

impl Render for Ingame {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let viewport = window.viewport_size();
        let width = f32::from(viewport.width) - statistics::WIDTH - 2.0 * PADDING;
        let height = f32::from(viewport.height) - HEADER - 2.0 * PADDING;
        let side = width.min(height).max(1.0);
        let scale = window.scale_factor();
        self.wheel.update(cx, |wheel, cx| wheel.resize(side, scale, cx));

        let body = div().flex_1().min_h_0().flex();
        let body = match self.session.read(cx).simulation() {
            Some(simulation) => body
                .child(
                    div()
                        .relative()
                        .flex_1()
                        .flex()
                        .items_center()
                        .justify_center()
                        .child(self.wheel.clone())
                        .child(resources(simulation)),
                )
                .child(self.statistics.clone()),
            None => body.items_center().justify_center().child(
                div()
                    .flex()
                    .flex_col()
                    .items_center()
                    .gap_2()
                    .child(div().text_size(px(18.0)).child("Paste a fit to start"))
                    .child(div().text_color(rgb(theme::MUTED)).child("In EFT format, or as a link to EVEShip.fit")),
            ),
        };
        div().size_full().flex().flex_col().child(self.header(cx)).child(body)
    }
}

fn title(simulation: &Simulation) -> Div {
    let fit = simulation.fit();
    let ship = simulation.game().type_name(fit.ship.type_id).unwrap_or("Unknown ship");
    let violations = simulation.violations();
    div()
        .flex()
        .items_center()
        .gap_3()
        .text_size(px(16.0))
        .child(SharedString::from(ship.to_owned()))
        .children(fit.name.clone().map(|name| div().text_color(rgb(theme::MUTED)).child(name)))
        .when(violations > 0, |title| {
            let noun = if violations == 1 { "problem" } else { "problems" };
            title.child(div().text_size(px(13.0)).text_color(rgb(theme::BAD)).child(format!("{violations} {noun}")))
        })
}

/// What is left of the CPU and powergrid.
fn resources(simulation: &Simulation) -> impl IntoElement {
    let line = |label: &'static str, used: &str, total: &str| {
        let total = simulation.ship(total).unwrap_or(0.0);
        let left = total - simulation.ship(used).unwrap_or(0.0);
        let decimals = |value| number(value, 1, Rounding::Nearest);
        div().flex().flex_col().items_end().child(div().text_color(rgb(theme::MUTED)).child(label)).child(
            div()
                .flex()
                .child(div().when(left < 0.0, |text| text.text_color(rgb(theme::BAD))).child(decimals(left)))
                .child(format!("/{}", decimals(total))),
        )
    };
    div()
        .absolute()
        .right(px(PADDING))
        .bottom(px(PADDING))
        .flex()
        .flex_col()
        .gap_2()
        .line_height(relative(1.2))
        .child(line("CPU", "cpuLoad", "cpuOutput"))
        .child(line("Power Grid", "powerLoad", "powerOutput"))
}

pub fn button(id: &'static str, label: &'static str) -> Stateful<Div> {
    div()
        .id(id)
        .px_3()
        .py_1()
        .border_1()
        .border_color(rgb(theme::BUTTON_EDGE))
        .bg(rgb(theme::BUTTON))
        .cursor_pointer()
        .hover(|style| style.bg(rgb(theme::BUTTON_ACTIVE)).border_color(rgb(theme::BUTTON_ACTIVE_EDGE)))
        .child(label)
}
