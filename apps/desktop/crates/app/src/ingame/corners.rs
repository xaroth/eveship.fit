//! What is around the wheel: the name, what is wrong, the bays, the history and the resources.

use std::time::Duration;

use fitting::{
    Simulation, Slot, Subject,
    format::{Rounding, number},
};
use gpui::{
    AnyElement, App, Context, Entity, FontWeight, IntoElement, MouseButton, SharedString, Subscription, Task, Window,
    div, prelude::*, relative, rgb,
};
use gpui_base::input::{Input, InputEvent, InputState};

use super::{
    bay::Bay,
    bonuses,
    info::{self, Side},
    save,
};
use crate::{
    layout::Shared,
    root::Close,
    session::Switched,
    textures::{Paint, Source},
    theme,
    ui::{Place, Reach, dialog::editor_style, icon, measure, outline, texture, tip, tip_with, u},
};

const COPIED_TIME: Duration = Duration::from_secs(2);
const NAME_WIDTH: f32 = 114.0;
/// How many fits the history has room for.
const ENTRIES: usize = 25;

pub struct Corners {
    shared: Shared,
    bays: [Entity<Bay>; 3],
    /// While the fit gets another name.
    renaming: Option<(Entity<InputState>, Subscription)>,
    /// While it says that the link is copied.
    copied: Option<Task<()>>,
}

impl Corners {
    pub fn new(shared: Shared, cx: &mut Context<Self>) -> Self {
        cx.observe(&shared.session, |_, _, cx| cx.notify()).detach();
        cx.subscribe(&shared.session, |this, _, Switched, _| (this.renaming, this.copied) = (None, None)).detach();
        let bays = [Slot::Cargo, Slot::DroneBay, Slot::FighterBay];
        let bays = bays.map(|bay| cx.new(|cx| Bay::new(bay, shared.clone(), cx)));
        Self { shared, bays, renaming: None, copied: None }
    }

    fn rename(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let session = self.shared.session.read(cx);
        let Some(simulation) = session.simulation() else { return };
        let name = simulation.fit().name.clone().unwrap_or_default();
        let ship = simulation.game().type_name(simulation.fit().ship.type_id).unwrap_or("Unknown").to_owned();
        let input = cx.new(|cx| {
            let mut input = InputState::new(window, cx).default_value(name).placeholder(ship);
            input.set_editor_style(editor_style());
            input
        });
        input.update(cx, |input, cx| {
            input.focus(window, cx);
            input.select_all(window, cx);
        });
        let events = cx.subscribe(&input, |this, input, event, cx| {
            if matches!(event, InputEvent::PressEnter { .. } | InputEvent::Blur) && this.renaming.take().is_some() {
                let name = input.read(cx).value();
                this.shared.session.update(cx, |session, cx| {
                    session.edit(
                        |current| {
                            let changed = current.fit().name.as_deref().unwrap_or_default() != name.trim();
                            changed.then(|| current.with_name(name.trim()))
                        },
                        cx,
                    );
                });
                cx.notify();
            }
        });
        self.renaming = Some((input, events));
        cx.notify();
    }

    fn copy_link(&mut self, cx: &mut Context<Self>) {
        let fit = self.shared.session.read(cx).simulation().map(|simulation| simulation.fit().clone());
        if fit.is_some_and(|fit| save::copy(&self.shared, |game| game.to_link(&fit), cx)) {
            self.copied = Some(cx.spawn(async move |this, cx| {
                cx.background_executor().timer(COPIED_TIME).await;
                let _ = this.update(cx, |this, cx| {
                    this.copied = None;
                    cx.notify();
                });
            }));
            cx.notify();
        }
    }

    fn name(&self, title: &str, ship: i32, cx: &Context<Self>) -> AnyElement {
        let name = match &self.renaming {
            Some((input, _)) => div()
                .w(u(NAME_WIDTH))
                .px(u(2.0))
                .bg(rgb(theme::INPUT))
                .border_1()
                .border_color(rgb(theme::INPUT_BORDER))
                .on_action(cx.listener(|this, _: &Close, _, cx| {
                    this.renaming = None;
                    cx.notify();
                }))
                .child(Input::new(input))
                .into_any_element(),
            None => {
                let name = div()
                    .id("name")
                    .reach()
                    .max_w(u(NAME_WIDTH))
                    .truncate()
                    .on_click(cx.listener(|this, _, window, cx| this.rename(window, cx)))
                    .child(SharedString::from(title.to_owned()));
                tip("name-tip", "Rename Fit", name).into_any_element()
            }
        };
        let session = self.shared.session.clone();
        let place = Place::default();
        let info = div()
            .id("info")
            .child(measure(&place))
            .tab_index(0)
            .focus_visible(|style| outline(style).opacity(1.0))
            .opacity(0.6)
            .hover(|style| style.opacity(1.0))
            .on_click(move |_, _, cx| {
                info::show(&session, (ship, Subject::Hull), place.get(), Side::Right, cx);
            })
            .child(texture(info::ICON, 16.0));
        let link = div()
            .id("link")
            .tab_index(0)
            .focus_visible(|style| outline(style).opacity(1.0))
            .mx(u(2.0))
            .opacity(0.6)
            .hover(|style| style.opacity(1.0))
            .on_click(cx.listener(|this, _, _, cx| this.copy_link(cx)))
            .child(texture("eveicon/system_icons/link_16px", 12.0));
        let copied = if self.copied.is_some() { "Link copied" } else { "Link Fit" };
        div()
            .absolute()
            .left(u(12.0))
            .top(u(69.0))
            .flex()
            .items_center()
            .gap(u(2.0))
            .child(tip_with("info-tip", bonuses::content(&self.shared.session, ship), info))
            .child(tip("link-tip", copied, link))
            .child(name)
            .into_any_element()
    }

    fn history(&self, is_structure: bool, cx: &Context<Self>) -> impl IntoElement + use<> {
        let session = self.shared.session.read(cx);
        let history = session.history();
        let position = history.position();
        let arrow = |id: &'static str, name: &'static str, to: Option<usize>| {
            let shared = self.shared.clone();
            div()
                .id(id)
                .px(u(2.0))
                .when(to.is_some(), |arrow| arrow.reach())
                .opacity(if to.is_some() { 0.6 } else { 0.25 })
                .when_some(to, |arrow, to| {
                    arrow
                        .hover(|style| style.opacity(1.0))
                        .on_click(move |_, _, cx| shared.session.update(cx, |session, cx| session.go_to(to, cx)))
                })
                .child(texture(name, 10.0))
        };
        let back = position.checked_sub(1);
        let forward = Some(position + 1).filter(|&next| next < history.len());
        let entries = (0..history.len().min(ENTRIES)).map(|index| {
            let colour = match index {
                _ if index == position => theme::HISTORY_CURRENT,
                _ if index % 2 == 0 => theme::HISTORY_ENTRY,
                _ => theme::HISTORY_ENTRY_ALT,
            };
            let (go, show) = (self.shared.session.clone(), self.shared.session.clone());
            div()
                .id(("history", index))
                .reach()
                .flex_none()
                .w(u(7.0))
                .h(u(if index == position { 15.0 } else { 11.0 }))
                .bg(rgb(colour))
                .hover(|style| style.bg(rgb(theme::HISTORY_CURRENT)))
                .on_hover(move |over, _, cx| {
                    show.update(cx, |session, cx| match session.history().get(index).cloned() {
                        Some(fit) if *over => session.preview(|_| Some(fit), cx),
                        _ => session.clear_preview(cx),
                    });
                })
                .on_click(move |_, _, cx| go.update(cx, |session, cx| session.go_to(index, cx)))
        });
        let entries = div()
            .w(u(282.0))
            .h(u(17.0))
            .flex()
            .items_center()
            .gap(u(3.0))
            .px(u(2.0))
            .bg(rgb(theme::HISTORY))
            .border_1()
            .border_color(rgb(theme::HISTORY_BORDER))
            .children(entries);
        let bar = div()
            .flex()
            .items_center()
            .child(arrow("back", "shared/triangleleft", back))
            .child(entries)
            .child(arrow("forward", "shared/triangleright", forward));
        let title = "Simulation History";
        let place = div().absolute().left(u(191.0)).bottom(u(17.0)).flex().flex_col().gap(u(4.0));
        // The services of a structure are where the title would be.
        if is_structure {
            place.child(tip("history-tip", title, bar))
        } else {
            place.child(div().ml(u(14.0)).child(title)).child(bar)
        }
    }
}

impl Render for Corners {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let session = self.shared.session.read(cx);
        let layer = div().absolute().left_0().top_0().size_full();
        let (Some(current), Some(shown)) = (session.simulation(), session.shown()) else { return layer };
        let bays = self.bays.iter().zip([shown.cargo(), shown.drone_bay(), shown.fighter_bay()]);
        // A ship has only a bay for fighters when it has one.
        let bays = bays.enumerate().filter(|(index, (_, usage))| *index < 2 || usage.total > 0.0 || usage.used > 0.0);
        let bays = bays.map(|(_, (bay, _))| bay.clone());
        layer
            .child(self.name(current.title(), shown.fit().ship.type_id, cx))
            .child(violations(shown))
            .child(
                div()
                    .absolute()
                    .left(u(11.0))
                    .bottom(u(17.0))
                    .flex()
                    .flex_col()
                    .gap(u(4.0))
                    .on_mouse_down(MouseButton::Left, |_, _, _| {})
                    .children(bays),
            )
            .child(self.history(current.is_structure(), cx))
            .child(resources(shown))
    }
}

fn violations(simulation: &Simulation) -> impl IntoElement {
    let found = simulation.violations();
    let kinds = [
        ("Fitting Alert", "classes/fitting/warninggroup", theme::VIOLATION_ERROR, found.errors),
        ("Missing Skills", "classes/fitting/warningskills", theme::VIOLATION_SKILL, found.skills),
        ("Fitting Warning", "classes/fitting/warninggroup", theme::VIOLATION_NOTICE, found.notices),
    ];
    let icons = kinds.into_iter().filter(|(.., texts)| !texts.is_empty()).map(|(title, name, colour, texts)| {
        let source = Source::Ui(name);
        let count = texts.len().to_string();
        let sign = div()
            .relative()
            .child(icon(source, 28.0, Paint::Tint(colour)))
            .child(div().absolute().left(u(26.0)).top(u(-2.0)).text_size(u(11.0)).child(count));
        let list = move |_: &mut Window, _: &mut App| {
            let title = div().text_color(rgb(colour)).font_weight(FontWeight::SEMIBOLD).child(title.to_uppercase());
            let lines = texts.iter().map(|text| {
                div()
                    .flex()
                    .items_center()
                    .gap(u(6.0))
                    .child(icon(source, 18.0, Paint::Tint(colour)))
                    .child(SharedString::from(text.clone()))
            });
            div().flex().flex_col().gap(u(4.0)).child(title).children(lines).into_any_element()
        };
        tip_with(title, list, sign)
    });
    div().absolute().left(u(12.0)).top(u(91.0)).flex().gap(u(14.0)).children(icons)
}

/// What is left of the CPU and powergrid.
fn resources(simulation: &Simulation) -> impl IntoElement {
    let line = |label: &'static str, free: &str, total: &str| {
        let value = |name| simulation.ship(name).unwrap_or(0.0);
        let left = value(free);
        let decimals = |value| number(value, 1, Rounding::Nearest);
        div().flex().flex_col().items_end().child(div().font_weight(FontWeight::SEMIBOLD).child(label)).child(
            div().when(left < 0.0, |text| text.text_color(rgb(theme::VIOLATION_ERROR))).child(format!(
                "{}/{}",
                decimals(left),
                decimals(value(total))
            )),
        )
    };
    div()
        .absolute()
        .right(u(10.0))
        .bottom(u(17.0))
        .flex()
        .flex_col()
        .gap(u(10.0))
        .line_height(relative(1.23))
        .child(line("CPU", "cpuFree", "cpuOutput"))
        .child(line("Power Grid", "powerFree", "powerOutput"))
}
