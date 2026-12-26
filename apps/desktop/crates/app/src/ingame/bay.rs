use std::collections::HashMap;

use fitting::{
    Placement, RollKind, Simulation, Slot, Stack, Usage,
    format::{Rounding, number},
};
use gpui::{
    Anchor, AnyElement, App, ClickEvent, Context, Div, DragMoveEvent, Entity, FocusHandle, Focusable, FontWeight,
    IntoElement, MouseButton, MouseDownEvent, Pixels, Point, SharedString, Stateful, Subscription, Window, anchored,
    deferred, div, prelude::*, rgb,
};
use gpui_base::input::{Escape, Input, InputEvent, InputState, MoveDown, MoveUp};

use super::{
    arrange::Arrangement,
    dragged::{Dragged, copies},
    fighters::Fighters,
    lines,
};
use crate::{
    layout::Shared,
    session::{ManageFighters, Mutate, Mutating, Session, Switched},
    textures::{Paint, Source},
    theme,
    ui::{
        Entry, Place, Reach, action, dialog::editor_style, icon, measure, outline, texture, tip_with, type_icon, u,
        window_sized,
    },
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
    /// The tubes, above the list of the fighter bay.
    fighters: Option<Entity<Fighters>>,
    /// The row of the cargo the pointer is on.
    hovered_row: Option<i32>,
    /// What something is dragged over.
    over: Option<(Surface, bool)>,
    /// Of the open list, and of the bay itself, which the window to mutate in goes beside.
    panel: Place,
    button: Place,
    /// The keys go from the bay into its list, and back.
    button_focus: FocusHandle,
    panel_focus: FocusHandle,
    /// A count is typed in which is not taken yet, so Escape is for that.
    typing: bool,
}

/// The number of a row, which can be typed in.
struct Count {
    input: Entity<InputState>,
    /// Of the button that removes the row.
    remove: FocusHandle,
    _events: Subscription,
}

/// What tells a row apart from the others, whatever its number.
type Row = (i32, Option<i32>);
/// The count of a row, and where the keys are on its button that removes it.
type Fields = (Entity<InputState>, FocusHandle);

#[derive(Clone, Copy, PartialEq)]
enum Surface {
    Button,
    List,
}

/// What dropping on a bay does.
fn dropped(bay: Slot, dragged: Dragged, copy: bool, current: &Simulation) -> Option<fitting::Fit> {
    match dragged {
        Dragged::Type(type_id) => current.with_type(type_id, Some(bay)),
        Dragged::Stored(from, _) if from == bay => None,
        Dragged::Stored(_, type_id) if copy => current.with_type(type_id, Some(bay)),
        Dragged::Stored(from, type_id) => current.with_type_from(from, type_id, Some(bay)),
        Dragged::Item(at, _) if bay != Slot::Cargo => current.with_bay_item(at, Some(bay), copy),
        Dragged::Slot(slot, _) if copy && matches!(bay, Slot::Cargo | Slot::FighterBay) => {
            current.with_copied_to_bay(slot, bay)
        }
        Dragged::Slot(Slot::FighterTube(tube), _) if bay == Slot::FighterBay => current.with_unloaded(tube),
        Dragged::Slot(slot, _) if bay == Slot::Cargo => current.with_unfit_to_cargo(slot),
        _ => None,
    }
}

/// Where a click leaves an open bay open: the item browser, to add more from.
fn keeps_open(position: Point<Pixels>, cx: &App) -> bool {
    cx.global::<Arrangement>().browser().is_some_and(|browser| browser.contains(&position))
}

/// Another number of a row; none takes it out.
fn with_count(current: &Simulation, bay: Slot, stack: Stack, count: u32) -> Option<fitting::Fit> {
    match stack.mutated_from {
        None => current.with_quantity(bay, stack.type_id, count),
        Some(base) if bay == Slot::DroneBay => current.with_mutated_drone_quantity(base, count as usize),
        Some(_) => current.with_item_quantity(stack.at, count),
    }
}

/// Where the unmutated drones of a type are in the fit.
fn plain_drones(current: &Simulation, type_id: i32) -> Vec<usize> {
    let items = current.fit().items.iter().enumerate();
    let drones =
        items.filter(|(_, item)| item.slot == Slot::DroneBay && item.type_id == type_id && item.mutation.is_none());
    drones.map(|(at, _)| at).collect()
}

impl Bay {
    pub fn new(slot: Slot, shared: Shared, cx: &mut Context<Self>) -> Self {
        cx.observe(&shared.session, |_, _, cx| cx.notify()).detach();
        cx.subscribe(&shared.session, |this, _, Switched, cx| {
            // A count that is typed in would go to the other fit.
            this.typing = false;
            this.set_open(false, cx);
        })
        .detach();
        let fighters = (slot == Slot::FighterBay).then(|| {
            cx.subscribe(&shared.session, |this, _, ManageFighters, cx| this.set_open(true, cx)).detach();
            cx.new(|cx| Fighters::new(shared.clone(), cx))
        });
        let (this, overlays, session) = (cx.weak_entity(), shared.overlays.clone(), shared.session.clone());
        cx.intercept_keystrokes(move |event, window, cx| {
            // What is on top is what Escape closes: a menu, a dialog or the window to mutate in.
            let covered = overlays.read(cx).is_open() || !session.read(cx).popup.is_empty();
            if event.keystroke.key == "escape" && !covered {
                let _ = this.update(cx, |this, cx| {
                    if this.typing {
                        return;
                    }
                    if this.open && this.panel_focus.contains_focused(window, cx) {
                        window.focus(&this.button_focus, cx);
                    }
                    this.set_open(false, cx);
                });
            }
        })
        .detach();
        Self {
            slot,
            shared,
            open: false,
            hovered: false,
            fighters,
            hovered_row: None,
            over: None,
            panel: Place::default(),
            button: Place::default(),
            button_focus: cx.focus_handle().tab_index(0).tab_stop(true),
            panel_focus: cx.focus_handle(),
            typing: false,
        }
    }

    fn set_open(&mut self, open: bool, cx: &mut Context<Self>) {
        if self.open == open {
            return;
        }
        self.open = open;
        if !open && self.hovered_row.take().is_some() {
            self.shared.session.update(cx, |session, cx| session.clear_preview(cx));
        }
        cx.notify();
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

    fn drop(&mut self, dragged: Dragged, window: &Window, cx: &mut Context<Self>) {
        let (bay, copy) = (self.slot, copies(window.modifiers()));
        self.over = None;
        self.edit(move |current| dropped(bay, dragged, copy, current), cx);
    }

    fn drag_over(&mut self, surface: Surface, event: &DragMoveEvent<Dragged>, cx: &mut Context<Self>) {
        let (at, dragged) = (event.event.position, *event.drag(cx));
        let session = self.shared.session.clone();
        if !event.bounds.contains(&at) {
            if self.over.is_some_and(|(on, _)| on == surface) {
                self.over = None;
                session.update(cx, |session, cx| session.clear_preview(cx));
            }
            return;
        }
        // A fighter brought to the bay opens it, so it can go in a tube.
        if surface == Surface::Button && self.fighters.is_some() && self.takes_fighter(dragged, cx) {
            self.set_open(true, cx);
        }
        let copy = copies(event.event.modifiers);
        let on_tubes = self.fighters.as_ref().is_some_and(|tubes| self.open && tubes.read(cx).covers(at));
        // The tubes show their own preview.
        if surface == Surface::List && on_tubes {
            self.over = Some((surface, copy));
        } else if self.over != Some((surface, copy)) || !session.read(cx).is_preview() {
            self.over = Some((surface, copy));
            let bay = self.slot;
            session.update(cx, |session, cx| session.preview(|current| dropped(bay, dragged, copy, current), cx));
        }
    }

    fn takes_fighter(&self, dragged: Dragged, cx: &App) -> bool {
        let (Dragged::Type(type_id) | Dragged::Stored(Slot::Cargo, type_id)) = dragged else { return false };
        let current = self.shared.session.read(cx).simulation();
        current.is_some_and(|current| {
            current.game().placement(type_id) == Some(Placement::FighterBay) && current.can_fit(type_id)
        })
    }

    /// Whether what is in the cargo can be fitted from there.
    fn fits(&self, simulation: &Simulation, stack: Stack) -> bool {
        let type_id = stack.mutated_from.unwrap_or(stack.type_id);
        self.slot == Slot::Cargo && simulation.game().placement(type_id).is_some_and(|place| place != Placement::Cargo)
    }

    /// One of a row goes where EVE would, out of the cargo; a mutated one keeps its roll.
    fn fit(&mut self, stack: Stack, cx: &mut Context<Self>) {
        let Stack { type_id, mutated_from, at, .. } = stack;
        self.shared.session.update(cx, |session, cx| match mutated_from {
            Some(base) => session.fit_item(at, base, None, false, cx),
            None => session.fit_stored(Slot::Cargo, type_id, None, cx),
        });
    }

    fn hover(&mut self, stack: Stack, over: bool, cx: &mut Context<Self>) {
        let Stack { type_id, mutated_from, at, .. } = stack;
        // Nothing changes while something is carried over it.
        if cx.has_active_drag() {
            return;
        }
        if over {
            self.hovered_row = Some(type_id);
        } else if self.hovered_row == Some(type_id) {
            self.hovered_row = None;
        }
        self.shared.session.update(cx, |session, cx| match mutated_from {
            Some(base) if over => session.try_item(at, base, None, false, cx),
            Some(_) => session.clear_preview(cx),
            None => session.hover_stored(type_id, over, cx),
        });
    }

    /// Mutates a row as it is asked to, at the base values, and opens the window for it beside the list.
    fn mutate(&mut self, stack: Stack, cx: &mut Context<Self>) {
        let Stack { type_id, mutated_from, at, .. } = stack;
        let is_drone = self.slot == Slot::DroneBay;
        // As the website: a drone's beside the bay, an item of the cargo's beside the list.
        let anchor = if is_drone { self.button.get() } else { self.panel.get() };
        let base = mutated_from.unwrap_or(type_id);
        self.shared.session.update(cx, |session, cx| {
            let Some(current) = session.simulation() else { return };
            let roll = current
                .game()
                .mutaplasmids_of(base)
                .first()
                .map(|&mutaplasmid| current.game().roll_mutation(base, mutaplasmid, RollKind::Base));
            let target = if is_drone {
                if mutated_from.is_none() {
                    let refs = plain_drones(current, type_id);
                    session.edit(|current| current.with_drones_mutation(&refs, roll.as_ref()), cx);
                }
                Mutating::Drones(base)
            } else if mutated_from.is_some() {
                Mutating::Cargo { at, base }
            } else {
                let Some((fit, at)) = current.with_bay_item_mutation(at, roll.as_ref()) else { return };
                session.edit(|_| Some(fit), cx);
                Mutating::Cargo { at, base }
            };
            cx.emit(Mutate { target, anchor, left: false });
        });
    }

    fn unmutate(&mut self, stack: Stack, cx: &mut Context<Self>) {
        let Stack { mutated_from, at, .. } = stack;
        let is_drone = self.slot == Slot::DroneBay;
        self.edit(
            move |current| match mutated_from {
                Some(base) if is_drone => {
                    current.with_drones_mutation(&current.game().mutated_drones(current.fit(), base)?.refs, None)
                }
                _ => current.with_bay_item_mutation(at, None).map(|(fit, _)| fit),
            },
            cx,
        );
    }

    /// Fit to Ship, and mutating, as EVE does with a mutaplasmid on an item in the cargo or the drone bay.
    fn row_menu(&mut self, stack: Stack, event: &MouseDownEvent, cx: &mut Context<Self>) {
        let Some(current) = self.shared.session.read(cx).simulation() else { return };
        let (game, this) = (current.game(), cx.entity());
        let mut entries = Vec::new();
        if self.fits(current, stack) {
            let this = this.clone();
            entries.push(Entry::new("Fit to Ship", move |_, cx| this.update(cx, |this, cx| this.fit(stack, cx))));
        }
        let mutated = stack.mutated_from.is_some();
        let has_roll =
            !mutated || current.fit().items.get(stack.at).is_some_and(|item| game.mutation_roll_of(item).is_some());
        if self.slot != Slot::FighterBay && game.can_mutate(stack.mutated_from.unwrap_or(stack.type_id)) && has_roll {
            if !entries.is_empty() {
                entries.push(Entry::Separator);
            }
            let label = if mutated { "Edit Mutation" } else { "Mutate" };
            let mutating = this.clone();
            entries.push(Entry::new(label, move |_, cx| {
                mutating.update(cx, |this, cx| this.mutate(stack, cx));
            }));
            if mutated {
                entries.push(Entry::new("Remove Mutation", move |_, cx| {
                    this.update(cx, |this, cx| this.unmutate(stack, cx));
                }));
            }
        }
        if !entries.is_empty() {
            self.shared.overlays.update(cx, |overlays, cx| overlays.open_menu(event.position, entries, cx));
        }
    }

    /// The number typed in a row takes its place, when it is one.
    fn set_count(&mut self, (type_id, mutated_from): Row, text: &str, cx: &mut Context<Self>) {
        let bay = self.slot;
        self.typing = false;
        let Some(count) = text.trim().parse::<u32>().ok().filter(|&count| count >= 1) else { return cx.notify() };
        self.edit(
            move |current| {
                let stacks = current.stacks(bay);
                let same = |stack: &Stack| (stack.type_id, stack.mutated_from) == (type_id, mutated_from);
                let stack = stacks.into_iter().find(same)?;
                with_count(current, bay, stack, count)
            },
            cx,
        );
        cx.notify();
    }

    /// A field for each row, which keeps up with its number while it is not typed in.
    fn counts(&mut self, window: &mut Window, cx: &mut Context<Self>) -> HashMap<Row, Fields> {
        let stacks = self.shared.session.read(cx).simulation().map(|current| current.stacks(self.slot));
        let mut counts = HashMap::new();
        for stack in stacks.filter(|_| self.open).into_iter().flatten() {
            let row = (stack.type_id, stack.mutated_from);
            let key = (row.0 as usize) << 1 | usize::from(row.1.is_some());
            let bay = cx.entity();
            let count = window.use_keyed_state(("count", key), cx, |window, cx| {
                let input = cx.new(|cx| {
                    let mut input = InputState::new(window, cx);
                    input.set_editor_style(editor_style());
                    input
                });
                let events = cx.subscribe_in(&input, window, move |_, input, event, window, cx| {
                    let text = input.read(cx).value();
                    let focused = input.focus_handle(cx).is_focused(window);
                    bay.update(cx, |bay, cx| match event {
                        InputEvent::Change => {
                            bay.typing = focused;
                            cx.notify();
                        }
                        InputEvent::PressEnter { .. } | InputEvent::Blur if bay.typing => bay.set_count(row, &text, cx),
                        _ => {}
                    });
                    cx.notify();
                });
                Count { input, remove: cx.focus_handle().tab_index(0).tab_stop(true), _events: events }
            });
            let (input, remove) = (count.read(cx).input.clone(), count.read(cx).remove.clone());
            let number = stack.quantity.to_string();
            let typed = self.typing && input.focus_handle(cx).is_focused(window);
            if !typed && input.read(cx).value() != number {
                input.update(cx, |input, cx| input.set_value(number, window, cx));
            }
            counts.insert(row, (input, remove));
        }
        counts
    }

    fn contents(
        &self,
        simulation: &Simulation,
        counts: &HashMap<Row, Fields>,
        window: &Window,
        cx: &Context<Self>,
    ) -> Div {
        let stacks = simulation.stacks(self.slot);
        let list = div().py(u(12.0)).flex().flex_col().gap(u(10.0)).map(|list| match self.fighters {
            // As wide as the tubes.
            Some(_) => list.w(u(462.0)).px(u(12.0)),
            None => list.w(u(370.0)).px(u(2.0)),
        });
        let list = list.children(self.fighters.clone());
        let launched = self.fighters.is_some()
            && simulation.fit().items.iter().any(|item| matches!(item.slot, Slot::FighterTube(_)));
        let bay = self.slot;
        let remove_all = action("remove-all", "Remove All", true).h(u(31.0)).px(u(14.0)).on_click(cx.listener(
            move |this, _, _, cx| {
                this.edit(move |current| current.with_empty_bay(bay), cx);
                this.set_open(false, cx);
            },
        ));
        let remove_all = div().flex().justify_center().child(remove_all);
        if stacks.is_empty() {
            let text = match self.slot {
                Slot::DroneBay => "No Drones Simulated",
                Slot::FighterBay => "No Fighters Simulated in Fighter Bay",
                _ => "No Cargo Items Simulated",
            };
            let none = match self.fighters {
                Some(_) => div().px(u(8.0)).py(u(6.0)).hover(|style| style.bg(rgb(theme::BAY_HOVER))),
                None => div().px(u(20.0)).py(u(5.0)),
            };
            return list.child(none.child(text)).when(launched, |list| list.child(remove_all));
        }
        let drones = (self.slot == Slot::DroneBay).then(|| {
            let active = simulation.ship("droneActive").unwrap_or(0.0);
            let most = simulation.character("maxActiveDrones").unwrap_or(0.0);
            div().px(u(8.0)).font_weight(FontWeight::SEMIBOLD).child(format!("Active drones: {active} / {most}"))
        });
        let fields = |stack: &Stack| counts.get(&(stack.type_id, stack.mutated_from));
        let rows = stacks.iter().enumerate().filter_map(|(index, &stack)| {
            // As the website, removing a row moves the keys on to the next, else back to the one before.
            let next = stacks.get(index + 1).or_else(|| stacks.get(index.checked_sub(1)?));
            let next = next.and_then(fields).map(|(_, remove)| remove.clone());
            Some(self.row(simulation, stack, fields(&stack)?, next, window, cx))
        });
        list.children(drones).child(div().children(rows)).child(remove_all)
    }

    fn edit(&mut self, change: impl FnOnce(&Simulation) -> Option<fitting::Fit>, cx: &mut Context<Self>) {
        self.shared.session.update(cx, |session, cx| session.edit(change, cx));
    }

    fn row(
        &self,
        simulation: &Simulation,
        stack: Stack,
        (count, remove_focus): &Fields,
        next: Option<FocusHandle>,
        window: &Window,
        cx: &Context<Self>,
    ) -> impl IntoElement + use<> {
        let Stack { type_id, quantity, mutated_from, at, .. } = stack;
        let bay = self.slot;
        // Rows of the same type differ in where they start.
        let key = at;
        let is_drone = bay == Slot::DroneBay;
        let named = |type_id| simulation.game().type_name(type_id).unwrap_or("Unknown");
        let name = match mutated_from {
            Some(base) => format!("Mutated {}", named(base)),
            None => named(type_id).to_owned(),
        };
        let group = SharedString::from(format!("bay-{at}"));
        let step = |id: &'static str, texture_name: &'static str, to: u32| {
            div()
                .id((id, key))
                .opacity(0.6)
                .occlude()
                .hover(|style| style.opacity(1.0))
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.edit(move |current| with_count(current, bay, stack, to), cx);
                }))
                .child(texture(texture_name, 8.0))
        };
        let row = (type_id, mutated_from);
        let value = count.read(cx).value();
        let digits = value.len().max(1) as f32;
        let (up, down, back) = (count.clone(), count.clone(), count.clone());
        // Of the number typed in, or else of the row.
        let typed = move |count: &Entity<InputState>, cx: &App| {
            count.read(cx).value().trim().parse::<u32>().unwrap_or(quantity)
        };
        let field = div()
            .w(u(digits * 7.5 + 2.0))
            .line_height(u(18.0))
            .capture_action(cx.listener(move |this, _: &MoveUp, _, cx| {
                cx.stop_propagation();
                let number = typed(&up, cx) + 1;
                this.set_count(row, &number.to_string(), cx);
            }))
            .capture_action(cx.listener(move |this, _: &MoveDown, _, cx| {
                cx.stop_propagation();
                let number = typed(&down, cx).saturating_sub(1).max(1);
                this.set_count(row, &number.to_string(), cx);
            }))
            // Takes back what is typed; only without that does it close the bay.
            .capture_action(cx.listener(move |this, _: &Escape, window, cx| {
                if std::mem::take(&mut this.typing) {
                    cx.stop_propagation();
                    back.update(cx, |input, cx| input.set_value(quantity.to_string(), window, cx));
                    cx.notify();
                }
            }))
            // The input keeps this free after its caret, and would scroll the number out to do so.
            .child(div().mr(gpui::px(-10.0)).child(Input::new(count)));
        let focus = count.focus_handle(cx);
        let steps = div()
            .flex()
            .flex_col()
            .gap(u(2.0))
            .child(step("more", "shared/triangleup", quantity + 1))
            .child(step("fewer", "shared/triangledown", quantity.saturating_sub(1).max(1)));
        // The arrows take the place of the "x" while the pointer is on them, or the keys are in the field.
        let typing = focus.is_focused(window);
        let over = SharedString::from(format!("quantity-{at}"));
        let x = div().child("x").when(typing, |x| x.invisible()).group_hover(over.clone(), |style| style.invisible());
        let steps = steps
            .absolute()
            .left_0()
            .when(!typing, |steps| steps.invisible())
            .group_hover(over.clone(), |style| style.visible());
        let times = div().relative().flex().items_center().child(x).child(steps);
        let spinner = div()
            .id(("quantity", key))
            .flex()
            .items_center()
            .gap(u(4.0))
            .px(u(6.0))
            .py(u(5.0))
            .border_1()
            .border_color(theme::alpha(0, 0.0))
            .group(over)
            .hover(|style| style.border_color(rgb(theme::SPINNER_EDGE)))
            .when(typing, |style| style.bg(rgb(theme::SPINNER_FOCUS)).border_color(rgb(theme::SPINNER_FOCUS_EDGE)))
            .child(field)
            .child(times);
        let remove = div()
            .id(("remove", key))
            .track_focus(remove_focus)
            .focus_visible(|style| outline(style).opacity(1.0))
            .opacity(0.6)
            .hover(|style| style.opacity(1.0))
            .on_click(cx.listener(move |this, _, window, cx| {
                this.edit(
                    move |current| match mutated_from {
                        Some(_) => with_count(current, bay, stack, 0),
                        None => current.without_in_bay(bay, type_id),
                    },
                    cx,
                );
                if let Some(next) = &next {
                    window.focus(next, cx);
                } else if this.fighters.is_none() {
                    this.set_open(false, cx);
                    window.focus(&this.button_focus, cx);
                }
            }))
            .child(texture("eveicon/system_icons/close_16px", 16.0));
        let fits = self.fits(simulation, stack);
        // Which of a row of mutated drones would go is not known.
        let carried = match mutated_from {
            None => Some(Dragged::Stored(bay, type_id)),
            Some(_) if bay == Slot::Cargo => Some(Dragged::Item(at, type_id)),
            Some(_) => None,
        };
        // What the icon and the name are taken hold of by.
        let grab = |id: &'static str| {
            div().id((id, key)).when_some(carried, |grab, carried| grab.on_drag(carried, Dragged::image)).when(
                fits,
                |grab| {
                    grab.on_click(cx.listener(move |this, event: &ClickEvent, _, cx| {
                        // Enter fits it; with the pointer it takes a double click.
                        if event.click_count() == 2 || matches!(event, ClickEvent::Keyboard(_)) {
                            this.fit(stack, cx);
                        }
                    }))
                },
            )
        };
        div()
            .id(("stack", key))
            .group(group)
            .when(fits, |row| row.on_hover(cx.listener(move |this, over: &bool, _, cx| this.hover(stack, *over, cx))))
            .on_mouse_down(MouseButton::Right, cx.listener(move |this, event, _, cx| this.row_menu(stack, event, cx)))
            .flex()
            .items_center()
            .gap(u(8.0))
            .h(u(if is_drone { 64.0 } else { 32.0 }))
            .px(u(8.0))
            .hover(|style| style.bg(rgb(theme::BAY_HOVER)))
            .child(div().min_w(u(if is_drone { 52.0 } else { 62.0 })).flex().justify_end().child(spinner))
            .child(self.stack_icon(stack, grab("stored-icon")))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .child(
                        grab("stored-name")
                            .when(fits, |name| name.reach())
                            .flex()
                            .when(!is_drone, |name| name.justify_center())
                            .child(
                                div()
                                    .min_w_0()
                                    .truncate()
                                    .when(mutated_from.is_some(), |name| name.text_color(rgb(theme::MUTATED)))
                                    .child(name),
                            ),
                    )
                    .when(is_drone, |column| column.child(self.active_drones(stack, cx))),
            )
            .child(remove)
    }

    /// Its icon, which says what a drone does.
    fn stack_icon(&self, Stack { type_id, at, .. }: Stack, grab: Stateful<Div>) -> AnyElement {
        if self.slot != Slot::DroneBay {
            return grab.child(type_icon(type_id, 24.0)).into_any_element();
        }
        let session = self.shared.session.clone();
        let content = move |_: &mut Window, cx: &mut App| {
            let drone =
                session.read(cx).simulation().map(|current| lines::drone(current, lines::shown_drone(current, at)));
            drone.unwrap_or_else(div).into_any_element()
        };
        tip_with(("drone-tip", at), content, grab.child(type_icon(type_id, 60.0))).into_any_element()
    }

    /// A box for each drone that is or can be in space.
    fn active_drones(&self, stack: Stack, cx: &Context<Self>) -> impl IntoElement + use<> {
        let Stack { type_id, active, mutated_from, at, .. } = stack;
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
                .id(("drone", at << 8 | index as usize))
                .size(u(13.0))
                .bg(rgb(colour))
                .when(index < open.max(active), |one| {
                    one.reach().on_click(cx.listener(move |this, _, _, cx| {
                        this.edit(
                            move |current| match mutated_from {
                                Some(base) => current.with_active_mutated_drones(base, to as usize),
                                None => current.with_active_drones(type_id, to),
                            },
                            cx,
                        );
                    }))
                })
                .when(is_active, |one| one.child(texture("eveicon/system_icons/close_16px", 12.0)))
        });
        div().flex().items_center().gap(u(3.0)).mt(u(4.0)).child(div().mr(u(4.0)).child("Selected:")).children(boxes)
    }
}

impl Render for Bay {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let counts = self.counts(window, cx);
        // It was let go elsewhere.
        if self.over.is_some() && !cx.has_active_drag() {
            self.over = None;
            let session = self.shared.session.clone();
            cx.defer(move |cx| session.update(cx, |session, cx| session.clear_preview(cx)));
        }
        let session: &Session = self.shared.session.read(cx);
        let (Some(current), Some(shown)) = (session.simulation(), session.shown()) else { return div() };
        let Usage { used, total } = self.usage(shown);
        let decimals = |value| number(value, 1, Rounding::Nearest);
        let toggle = div()
            .id("bay")
            .track_focus(&self.button_focus)
            .focus_visible(outline)
            .child(measure(&self.button))
            .flex()
            .items_center()
            .gap(u(5.0))
            .line_height(u(16.0))
            .on_hover(cx.listener(|this, over, _, _| this.hovered = *over))
            .on_click(cx.listener(|this, event, window, cx| {
                this.set_open(!this.open, cx);
                // Into the list, which is drawn after all else.
                if this.open && matches!(event, ClickEvent::Keyboard(_)) {
                    window.focus(&this.panel_focus, cx);
                }
            }))
            .drag_over::<Dragged>(|style, _, _, _| style.bg(rgb(theme::BAY_HOVER)))
            .on_drag_move(cx.listener(|this, event, _, cx| this.drag_over(Surface::Button, event, cx)))
            .on_drop(cx.listener(|this, dragged: &Dragged, window, cx| this.drop(*dragged, window, cx)))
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
            let close = cx.listener(|this, event: &MouseDownEvent, _, cx| {
                // A click on the bay itself already does, and one in a menu is not a click away.
                let menu = this.shared.overlays.read(cx).is_open();
                let mutating = this.shared.session.read(cx).popup.contains(&event.position);
                if !this.hovered && !menu && !mutating && !keeps_open(event.position, cx) {
                    this.set_open(false, cx);
                }
            });
            let content = div()
                .id("contents")
                .track_focus(&self.panel_focus)
                .occlude()
                .max_h(u(480.0))
                .overflow_y_scroll()
                .bg(rgb(theme::MENU))
                .border_1()
                .border_color(rgb(theme::INPUT_BORDER))
                .on_mouse_down_out(close)
                .on_drag_move(cx.listener(|this, event, _, cx| this.drag_over(Surface::List, event, cx)))
                .on_drop(cx.listener(|this, dragged: &Dragged, window, cx| this.drop(*dragged, window, cx)))
                .child(self.contents(current, &counts, window, cx));
            let content = div().pb(u(4.0)).relative().child(content).child(measure(&self.panel));
            let anchored = anchored().anchor(Anchor::BottomLeft).snap_to_window().child(window_sized(cx, content));
            div().absolute().left_0().top_0().child(deferred(anchored))
        });
        div().relative().flex().child(toggle).children(popover)
    }
}
