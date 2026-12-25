use fitting::{
    Simulation, Slot, Stack, Usage,
    format::{Rounding, number},
};
use gpui::{
    Anchor, Context, Div, FontWeight, IntoElement, SharedString, Window, anchored, deferred, div, prelude::*, rgb,
};

use super::dragged::Dragged;
use crate::{
    layout::Shared,
    session::Session,
    textures::{Paint, Source},
    theme,
    ui::{action, icon, texture, type_icon, u},
};

/// EVE lets a ship have this many drones in space.
const MOST_DRONES: u32 = 5;

/// The cargo, drone or fighter bay: how full it is, and what is in it once opened.
pub struct Bay {
    slot: Slot,
    shared: Shared,
    open: bool,
    /// The pointer is on the bay itself.
    hovered: bool,
}

impl Bay {
    pub fn new(slot: Slot, shared: Shared, cx: &mut Context<Self>) -> Self {
        cx.observe(&shared.session, |_, _, cx| cx.notify()).detach();
        Self { slot, shared, open: false, hovered: false }
    }

    fn usage(&self, simulation: &Simulation) -> Usage {
        match self.slot {
            Slot::DroneBay => simulation.drone_bay(),
            Slot::FighterBay => simulation.fighter_bay(),
            _ => simulation.cargo(),
        }
    }

    fn icon(&self, simulation: &Simulation) -> &'static str {
        match self.slot {
            Slot::DroneBay => "windowicons/dronebay",
            Slot::FighterBay => "classes/shipui/fighters/iconfighterbay",
            _ if simulation.is_structure() => "windowicons/itemhangar",
            _ => "windowicons/ships",
        }
    }

    fn drop(&mut self, dragged: Dragged, cx: &mut Context<Self>) {
        let bay = self.slot;
        self.shared.session.update(cx, |session, cx| match dragged {
            Dragged::Type(type_id) => session.edit(|current| current.with_type(type_id, Some(bay)), cx),
            Dragged::Slot(slot, _) if bay == Slot::Cargo => {
                session.edit(|current| current.with_unfit_to_cargo(slot), cx);
            }
            _ => {}
        });
    }

    fn contents(&self, simulation: &Simulation, cx: &Context<Self>) -> Div {
        let stacks = simulation.stacks(self.slot);
        let list = div().w(u(370.0)).py(u(12.0)).px(u(2.0)).flex().flex_col().gap(u(10.0));
        if stacks.is_empty() {
            let text = match self.slot {
                Slot::DroneBay => "No Drones Simulated",
                Slot::FighterBay => "No Fighters Simulated in Fighter Bay",
                _ => "No Cargo Items Simulated",
            };
            return list.child(div().px(u(20.0)).py(u(5.0)).child(text));
        }
        let drones = (self.slot == Slot::DroneBay).then(|| {
            let active = simulation.ship("droneActive").unwrap_or(0.0);
            let most = simulation.character("maxActiveDrones").unwrap_or(0.0);
            div().px(u(8.0)).font_weight(FontWeight::SEMIBOLD).child(format!("Active drones: {active} / {most}"))
        });
        let bay = self.slot;
        let remove_all = action("remove-all", "Remove All", true)
            .h(u(31.0))
            .px(u(14.0))
            .on_click(cx.listener(move |this, _, _, cx| this.edit(move |current| current.with_empty_bay(bay), cx)));
        list.children(drones)
            .child(div().children(stacks.into_iter().map(|stack| self.row(simulation, stack, cx))))
            .child(div().px(u(8.0)).flex().child(remove_all))
    }

    fn edit(&mut self, change: impl FnOnce(&Simulation) -> Option<fitting::Fit>, cx: &mut Context<Self>) {
        self.shared.session.update(cx, |session, cx| session.edit(change, cx));
    }

    fn row(&self, simulation: &Simulation, stack: Stack, cx: &Context<Self>) -> impl IntoElement + use<> {
        let Stack { type_id, quantity, .. } = stack;
        let bay = self.slot;
        let key = type_id as usize;
        let is_drone = bay == Slot::DroneBay;
        let name = simulation.game().type_name(type_id).unwrap_or("Unknown").to_owned();
        let group = SharedString::from(format!("bay-{type_id}"));
        let step = |id: &'static str, texture_name: &'static str, to: u32| {
            div()
                .id((id, key))
                .opacity(0.6)
                .hover(|style| style.opacity(1.0))
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.edit(move |current| current.with_quantity(bay, type_id, to), cx);
                }))
                .child(texture(texture_name, 8.0))
        };
        let steps = div()
            .flex()
            .flex_col()
            .gap(u(2.0))
            .invisible()
            .group_hover(group.clone(), |style| style.visible())
            .child(step("more", "shared/triangleup", quantity + 1))
            .child(step("fewer", "shared/triangledown", quantity.saturating_sub(1).max(1)));
        let remove = div()
            .id(("remove", key))
            .opacity(0.6)
            .hover(|style| style.opacity(1.0))
            .on_click(cx.listener(move |this, _, _, cx| {
                this.edit(move |current| current.without_in_bay(bay, type_id), cx);
            }))
            .child(texture("eveicon/system_icons/close_16px", 16.0));
        div()
            .id(("stack", key))
            .group(group)
            .flex()
            .items_center()
            .gap(u(8.0))
            .h(u(if is_drone { 64.0 } else { 32.0 }))
            .px(u(8.0))
            .hover(|style| style.bg(rgb(theme::BAY_HOVER)))
            .child(
                div()
                    .min_w(u(if is_drone { 52.0 } else { 62.0 }))
                    .flex()
                    .items_center()
                    .justify_end()
                    .gap(u(4.0))
                    .child(steps)
                    .child(format!("{quantity} x")),
            )
            .child(type_icon(type_id, if is_drone { 60.0 } else { 24.0 }))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .child(div().truncate().child(name))
                    .when(is_drone, |column| column.child(self.active_drones(stack, cx))),
            )
            .child(remove)
    }

    /// A box for each drone that is or can be in space.
    fn active_drones(&self, stack: Stack, cx: &Context<Self>) -> impl IntoElement + use<> {
        let Stack { type_id, active, .. } = stack;
        let open = (active + stack.room).min(stack.quantity);
        let boxes = (0..MOST_DRONES.max(active)).map(|index| {
            let is_active = index < active;
            let colour = match index {
                _ if is_active => theme::BUTTON_ACTIVE,
                _ if index < open => theme::DRONE_BOX_OPEN,
                _ if index < stack.quantity => theme::DRONE_BOX,
                _ => theme::DRONE_BOX_EMPTY,
            };
            // The last one that is on turns off.
            let to = if index + 1 == active { index } else { index + 1 };
            div()
                .id(("drone", (type_id as usize) << 8 | index as usize))
                .size(u(13.0))
                .bg(rgb(colour))
                .when(index < open.max(active), |one| {
                    one.on_click(cx.listener(move |this, _, _, cx| {
                        this.edit(move |current| current.with_active_drones(type_id, to), cx);
                    }))
                })
                .when(is_active, |one| one.child(texture("eveicon/system_icons/close_16px", 12.0)))
        });
        div().flex().items_center().gap(u(3.0)).mt(u(4.0)).child(div().mr(u(4.0)).child("Selected:")).children(boxes)
    }
}

impl Render for Bay {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let session: &Session = self.shared.session.read(cx);
        let (Some(current), Some(shown)) = (session.simulation(), session.shown()) else { return div() };
        let Usage { used, total } = self.usage(shown);
        let decimals = |value| number(value, 1, Rounding::Nearest);
        let toggle = div()
            .id("bay")
            .flex()
            .items_center()
            .gap(u(5.0))
            .line_height(u(16.0))
            .on_hover(cx.listener(|this, over, _, _| this.hovered = *over))
            .on_click(cx.listener(|this, _, _, cx| {
                this.open = !this.open;
                cx.notify();
            }))
            .drag_over::<Dragged>(|style, _, _, _| style.bg(rgb(theme::BAY_HOVER)))
            .on_drop(cx.listener(|this, dragged: &Dragged, _, cx| this.drop(*dragged, cx)))
            .child(icon(Source::Ui(self.icon(current)), 32.0, Paint::Plain))
            .child(
                div()
                    .when(used > total, |text| text.text_color(rgb(theme::VIOLATION_ERROR)))
                    .flex()
                    .items_end()
                    .gap(u(5.0))
                    .child("/")
                    .child(div().flex().flex_col().items_end().child(decimals(used)).child(decimals(total)))
                    .child("m3"),
            );
        let popover = self.open.then(|| {
            let close = cx.listener(|this, _, _, cx| {
                // A click on the bay itself already does.
                if !this.hovered {
                    this.open = false;
                    cx.notify();
                }
            });
            let content = div()
                .id("contents")
                .occlude()
                .max_h(u(480.0))
                .overflow_y_scroll()
                .bg(rgb(theme::MENU))
                .border_1()
                .border_color(rgb(theme::INPUT_BORDER))
                .on_mouse_down_out(close)
                .on_drop(cx.listener(|this, dragged: &Dragged, _, cx| this.drop(*dragged, cx)))
                .child(self.contents(current, cx));
            let anchored =
                anchored().anchor(Anchor::BottomLeft).snap_to_window().child(div().pb(u(4.0)).child(content));
            div().absolute().left_0().top_0().child(deferred(anchored))
        });
        div().relative().flex().child(toggle).children(popover)
    }
}
