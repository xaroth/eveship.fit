use fitting::{Rack, Simulation, Slot, State, Subject};
use gpui::{
    AnyElement, ClickEvent, Context, DragMoveEvent, FocusHandle, IntoElement, MouseButton, MouseDownEvent, Window, div,
    prelude::*,
};

use super::{
    dragged::{Dragged, Onto, copies},
    info::{self, Side},
    slot,
};
use crate::{
    layout::Shared,
    textures::{Paint, Source},
    ui::{Place, Reach, icon, keys_within, measure, outline, steps_back, texture, tip, tip_with, u},
};

/// EVE always draws this many, those the structure does not have as a faint outline.
const SLOTS: u8 = 8;
const SIZE: f32 = 44.0;
const ACTION_SIZE: f32 = 15.5;

/// The service modules of a structure, below the wheel.
pub struct Services {
    shared: Shared,
    /// The slot that what the pointer carries would go in, and whether as a copy.
    over: Option<(Slot, bool)>,
    /// The slots and the columns of actions the pointer is on, and the slot whose actions show.
    hovered: Option<u8>,
    on_actions: Option<u8>,
    open: Option<u8>,
}

impl Services {
    pub fn new(shared: Shared, cx: &mut Context<Self>) -> Self {
        cx.observe(&shared.session, |_, _, cx| cx.notify()).detach();
        Self { shared, over: None, hovered: None, on_actions: None, open: None }
    }

    /// As CSS has it, the actions stay while the pointer is on them, which GPUI's groups do not do outside their slot.
    fn point_at(on: &mut Option<u8>, index: u8, over: bool) {
        if over {
            *on = Some(index);
        } else if *on == Some(index) {
            *on = None;
        }
    }

    fn drag_over(&mut self, event: &DragMoveEvent<Dragged>, cx: &mut Context<Self>) {
        let at = event.event.position;
        let from = f32::from(at.x - event.bounds.left()) / f32::from(event.bounds.size.width);
        let slot = Rack::Service.slot((from * f32::from(SLOTS)).clamp(0.0, f32::from(SLOTS - 1)) as u8);
        let over = event.bounds.contains(&at).then_some((slot, copies(event.event.modifiers)));
        if over != self.over {
            self.over = over;
            let dragged = *event.drag(cx);
            let (onto, copy) = (over.map(|(slot, _)| Onto::Slot(slot)), over.is_some_and(|(_, copy)| copy));
            self.shared.session.update(cx, |session, cx| dragged.preview(onto, copy, session, cx));
        }
    }

    fn slot(&self, shown: &Simulation, index: u8, keys: &(FocusHandle, bool), cx: &Context<Self>) -> AnyElement {
        let (focus, focused) = (&keys.0, keys.1);
        let place = Place::default();
        let session = self.shared.session.read(cx);
        let slot = Rack::Service.slot(index);
        let content = shown.content(slot);
        let type_in = |simulation: &Simulation| simulation.content(slot).map(|content| content.type_id);
        let is_new = session.is_preview() && session.simulation().and_then(type_in) != type_in(shown);
        let is_available = content.is_some() || index < shown.slots(Rack::Service);
        let is_offline = content.as_ref().is_some_and(|content| content.state == State::Offline);

        let frame = if content.is_some() && !is_new {
            "classes/fitting/slotpassive_structure"
        } else {
            "classes/fitting/stationserviceslotframe"
        };
        let image = match &content {
            Some(content) => {
                // Cooler than what is fitted.
                let paint = if is_new { Paint::Multiply(0xb3e6ff) } else { Paint::Plain };
                Some(icon(Source::Type(content.type_id), 36.0, paint))
            }
            None => is_available.then(|| texture("classes/fitting/stationserviceslot", 32.0)),
        };
        let body = div()
            .id(("service", usize::from(index)))
            .child(measure(&place))
            .relative()
            .size(u(SIZE))
            .when(!is_available, |body| body.opacity(0.1))
            .when(is_offline, |body| body.opacity(0.3))
            .child(
                div().when(content.is_none() && is_available, |frame| frame.opacity(0.4)).child(texture(frame, SIZE)),
            )
            .child(div().absolute().inset_0().flex().items_center().justify_center().children(image))
            .when(is_available, |body| {
                let anchor = place.clone();
                body.cursor_pointer()
                    .reach()
                    .on_click(cx.listener(move |this, event: &ClickEvent, _, cx| {
                        slot::press(&this.shared.session, slot, event.modifiers().shift, cx);
                    }))
                    .on_key_down(cx.listener(move |this, event, _, cx| {
                        if steps_back(event) {
                            slot::press(&this.shared.session, slot, true, cx);
                        }
                    }))
                    .on_mouse_down(
                        MouseButton::Right,
                        cx.listener(move |this, event: &MouseDownEvent, _, cx| {
                            let anchor = anchor.get();
                            let session = &this.shared.session;
                            let Some(current) = session.read(cx).simulation() else { return };
                            let entries = slot::menu(session, current, slot, anchor);
                            this.shared
                                .overlays
                                .update(cx, |overlays, cx| overlays.open_menu(event.position, entries, cx));
                        }),
                    )
                    .on_drop(cx.listener(move |this, dragged: &Dragged, window, cx| {
                        let copy = copies(window.modifiers());
                        this.shared.session.update(cx, |session, cx| dragged.drop(Onto::Slot(slot), copy, session, cx));
                    }))
            });

        let wrapper =
            div().id(("service-slot", usize::from(index))).relative().size(u(SIZE)).track_focus(focus).on_hover(
                cx.listener(move |this, over: &bool, _, cx| {
                    Self::point_at(&mut this.hovered, index, *over);
                    cx.notify();
                }),
            );
        let Some(content) = content.filter(|_| !is_new) else { return wrapper.child(body).into_any_element() };
        let body = body.on_drag(Dragged::Slot(slot, content.type_id), Dragged::image);
        let session = self.shared.session.clone();
        let tooltip = move |_: &mut Window, cx: &mut gpui::App| {
            let content = session.read(cx).simulation().and_then(|current| slot::tooltip(current, slot));
            content.unwrap_or_else(div).into_any_element()
        };
        let action = |id: &'static str, name: &'static str, label: &'static str| {
            let button = div()
                .id((id, usize::from(index)))
                .tab_index(0)
                .focus_visible(|style| outline(style).opacity(1.0))
                .opacity(0.7)
                .hover(|style| style.opacity(1.0))
                .child(texture(name, ACTION_SIZE));
            (label, button)
        };
        let unfit = action("unfit", "icons/38_16_200", "Unfit Module");
        let info = action("info", info::ICON, "Show Info");
        let type_id = content.type_id;
        let info_place = Place::default();
        let (anchor, info) = (info_place.clone(), (info.0, info.1.child(measure(&info_place))));
        let show = cx.listener(move |this: &mut Self, _: &ClickEvent, _: &mut Window, cx| {
            let session = &this.shared.session;
            let Some(current) = session.read(cx).simulation() else { return };
            let Some(at) = current.fit().items.iter().position(|item| item.slot == slot) else { return };
            info::show(session, (type_id, Subject::Item(at)), anchor.get(), Side::Right, cx);
        });
        let power = action("power", "icons/38_16_207", slot::power_label(content.state));
        let edit = |change: fn(&Simulation, Slot) -> Option<fitting::Fit>| {
            cx.listener(move |this: &mut Self, _: &ClickEvent, _: &mut Window, cx| {
                this.shared.session.update(cx, |session, cx| session.edit(|current| change(current, slot), cx));
            })
        };
        let actions = div()
            .id(("service-actions", usize::from(index)))
            .on_hover(cx.listener(move |this, over: &bool, _, cx| {
                Self::point_at(&mut this.on_actions, index, *over);
                cx.notify();
            }))
            .absolute()
            .bottom(u(SIZE))
            .left(u((SIZE - ACTION_SIZE) / 2.0))
            .pb(u(1.0))
            .flex()
            .flex_col_reverse()
            .when(!focused && self.open != Some(index), |actions| actions.invisible())
            .child(tip(("unfit-tip", usize::from(index)), unfit.0, unfit.1.on_click(edit(Simulation::without))))
            .child(tip(("info-tip", usize::from(index)), info.0, info.1.on_click(show)))
            .child(tip(("power-tip", usize::from(index)), power.0, power.1.on_click(edit(slot::toggled_power))));
        wrapper.child(tip_with(("service-tip", usize::from(index)), tooltip, body)).child(actions).into_any_element()
    }
}

impl Render for Services {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        // It was let go elsewhere.
        if self.over.is_some() && !cx.has_active_drag() {
            self.over = None;
            let session = self.shared.session.clone();
            cx.defer(move |cx| session.update(cx, |session, cx| session.clear_preview(cx)));
        }
        // Opened by its slot, and kept by its actions.
        if let Some(index) = self.hovered {
            self.open = Some(index);
        } else if self.open != self.on_actions {
            self.open = None;
        }
        // As the website, the actions show while the keys are on the slot or one of them.
        let keys: Vec<_> =
            (0..SLOTS).map(|index| keys_within(("service-keys", usize::from(index)), window, cx)).collect();
        let shown = self.shared.session.read(cx).shown().filter(|shown| shown.is_structure());
        let slots = shown.map(|shown| {
            (0..SLOTS).zip(&keys).map(|(index, keys)| self.slot(shown, index, keys, cx)).collect::<Vec<_>>()
        });
        div()
            .id("services")
            .flex()
            .gap(u(4.0))
            .on_drag_move(cx.listener(|this, event, _, cx| this.drag_over(event, cx)))
            .children(slots.into_iter().flatten())
    }
}
