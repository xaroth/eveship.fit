//! What the slots on the wheel and those below it have in common.

use fitting::{
    Fit, Game, Rack, RollKind, Simulation, Slot, State, Subject,
    format::{Rounding, number},
};
use gpui::{App, Div, Entity, Pixels, Point, Window, div, point, prelude::*, rgb};

use super::{
    WHEEL,
    info::{self, Side},
    lines,
    wheel::UNITS,
};
use crate::{
    root::SIZE,
    session::{Mutate, Mutating, Session},
    theme,
    ui::Entry,
};

/// Shows what goes in it, or changes the state of what is in it.
pub fn press(session: &Entity<Session>, slot: Slot, back: bool, cx: &mut App) {
    session.update(cx, |session, cx| {
        if session.simulation().is_some_and(|current| current.content(slot).is_none()) {
            session.browse(slot, cx);
        } else {
            session.edit(|current| current.with_next_state(slot, back), cx);
        }
    });
}

/// From the pointer to where the window to mutate in starts, so it is beside the slot.
const BESIDE_SLOT: (f32, f32) = (28.0, 20.0);

/// Turns a module into its mutation at the base values, when it is none yet, and opens the window for it beside the
/// pointer, towards the middle of the wheel.
fn mutate(session: &Entity<Session>, slot: Slot, pointer: Point<Pixels>, window: &Window, cx: &mut App) {
    let left = pointer.x > window.viewport_size().width * ((WHEEL.0 + UNITS / 2.0) / SIZE.0);
    let side = if left { -BESIDE_SLOT.0 } else { BESIDE_SLOT.0 };
    let unit = window.rem_size();
    let at = point(pointer.x + unit * side, pointer.y - unit * BESIDE_SLOT.1);
    session.update(cx, |session, cx| {
        session.edit(|current| with_base_roll(current, slot), cx);
        cx.emit(Mutate { target: Mutating::Slot(slot), at, left });
    });
}

fn index_of(fit: &Fit, slot: Slot) -> Option<usize> {
    fit.items.iter().position(|item| item.slot == slot)
}

fn with_base_roll(current: &Simulation, slot: Slot) -> Option<Fit> {
    let at = index_of(current.fit(), slot)?;
    let item = &current.fit().items[at];
    if item.mutation.is_some() {
        return None;
    }
    let game = current.game();
    let mutaplasmid = *game.mutaplasmids_of(item.type_id).first()?;
    current.with_mutation(at, Some(&game.roll_mutation(item.type_id, mutaplasmid, RollKind::Base)))
}

fn unmutated(current: &Simulation, slot: Slot) -> Option<Fit> {
    current.with_mutation(index_of(current.fit(), slot)?, None)
}

/// Of a slot that was clicked at `pointer`.
pub fn menu(session: &Entity<Session>, current: &Simulation, slot: Slot, pointer: Point<Pixels>) -> Vec<Entry> {
    let edit = |change: fn(&Simulation, Slot) -> Option<Fit>| {
        let session = session.clone();
        move |_: &mut Window, cx: &mut App| {
            session.update(cx, |session, cx| session.edit(|current| change(current, slot), cx));
        }
    };
    let filter = Entry::new("Set Filter for Slot", {
        let session = session.clone();
        move |_, cx| session.update(cx, |session, cx| session.browse(slot, cx))
    });
    let Some(content) = current.content(slot) else { return vec![filter] };
    let at = index_of(current.fit(), slot);
    let side = if matches!(slot, Slot::Service(_)) { Side::Right } else { Side::Inward };
    let info = |label, type_id| {
        let subject = at.map_or(Subject::Type, Subject::Item);
        info::entry(label, session, (type_id, subject), pointer, side)
    };
    let mut entries = vec![info("Show Info", content.type_id), Entry::Separator];
    if let Some(charge) = content.charge {
        entries.extend([
            info("Show Charge Info", charge),
            Entry::new("Remove Charge", edit(Simulation::without_charge)).icon("icons/38_16_200"),
            Entry::Separator,
        ]);
    }
    if let Some(item) = index_of(current.fit(), slot).map(|at| &current.fit().items[at]) {
        let game = current.game();
        let base = item.mutation.as_ref().map_or(item.type_id, |mutation| mutation.base);
        if game.can_mutate(base) && (item.mutation.is_none() || game.mutation_roll_of(item).is_some()) {
            let label = if item.mutation.is_some() { "Edit Mutation" } else { "Mutate" };
            let session = session.clone();
            entries.push(Entry::new(label, move |window, cx| mutate(&session, slot, pointer, window, cx)));
        }
        if item.mutation.is_some() {
            entries.push(Entry::new("Remove Mutation", edit(unmutated)));
        }
        if !matches!(entries.last(), Some(Entry::Separator)) {
            entries.push(Entry::Separator);
        }
    }
    entries.extend([
        filter,
        Entry::new("Unfit", edit(Simulation::without)).icon("icons/38_16_200"),
        Entry::new("Move to Cargo", edit(Simulation::with_unfit_to_cargo)),
    ]);
    if !matches!(slot, Slot::Subsystem(_)) {
        entries.push(Entry::new(power_label(content.state), edit(toggled_power)).icon("icons/38_16_207"));
    }
    entries
}

/// Offline when it is on, and else as far on as a new module.
pub fn toggled_power(simulation: &Simulation, slot: Slot) -> Option<Fit> {
    let state = if simulation.content(slot)?.state == State::Offline { State::Active } else { State::Offline };
    simulation.with_state(slot, state)
}

pub fn power_label(state: State) -> &'static str {
    if state == State::Offline { "Put Online" } else { "Put Offline" }
}

/// The type at the top of what is said about a slot.
pub fn type_tooltip(game: &Game, type_id: i32) -> Div {
    lines::tooltip().child(lines::type_row(game, type_id, None))
}

pub fn tooltip(simulation: &Simulation, slot: Slot) -> Option<Div> {
    let content = simulation.content(slot)?;
    let (rack, _) = Rack::of(slot)?;
    let (game, items) = (simulation.game(), &simulation.fit().items);
    let index = items.iter().position(|item| item.slot == slot)?;
    let base = items[index].mutation.as_ref().and_then(|mutation| lines::mutated_from(game, mutation.base));
    let charge = content.charge.map(|charge| {
        let count = simulation.charges_in(slot).map(|count| number(count.into(), 0, Rounding::Down));
        lines::type_row(game, charge, count)
    });
    let effects = simulation.module_lines(index).into_iter().map(|one| lines::row(game, one));
    let module = if content.max_state == State::Online { "Passive Module" } else { "Module" };
    let (text, colour) = match (rack, content.state) {
        (Rack::Subsystem, _) => ("Active Subsystem".to_owned(), theme::TEXT),
        (Rack::Rig, State::Offline) => ("Inactive Rig".to_owned(), theme::MUTED),
        (Rack::Rig, _) => ("Active Rig".to_owned(), theme::TEXT),
        (_, State::Offline) => (format!("Offline {module}"), theme::MUTED),
        (_, State::Overload) => ("Overheated Module".to_owned(), theme::STATE_OVERLOAD),
        (_, State::Active) => ("Active Module".to_owned(), theme::STATE_ACTIVE),
        (_, State::Online) => (format!("Online {module}"), theme::TEXT),
    };
    let status = div().text_color(rgb(colour)).child(text);
    Some(type_tooltip(game, content.type_id).children(base).children(charge).children(effects).child(status))
}
