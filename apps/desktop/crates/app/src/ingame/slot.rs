//! What the slots on the wheel and those below it have in common.

use fitting::{Fit, Game, Rack, Simulation, Slot, State};
use gpui::{App, Div, Entity, FontWeight, Window, div, prelude::*, rgb};

use crate::{
    session::Session,
    theme,
    ui::{Entry, type_icon, u},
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

pub fn info(label: &'static str) -> Entry {
    Entry::missing(label).icon("icons/38_16_208")
}

pub fn menu(session: &Entity<Session>, current: &Simulation, slot: Slot) -> Vec<Entry> {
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
    let mut entries = vec![info("Show Info"), Entry::Separator];
    if content.charge.is_some() {
        entries.extend([
            info("Show Charge Info"),
            Entry::new("Remove Charge", edit(Simulation::without_charge)).icon("icons/38_16_200"),
            Entry::Separator,
        ]);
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
    div().flex().flex_col().gap(u(8.0)).child(type_line(game, type_id, None))
}

fn type_line(game: &Game, type_id: i32, count: Option<u32>) -> Div {
    let name = game.type_name(type_id).unwrap_or("Unknown");
    let text = count.map_or_else(|| name.to_owned(), |count| format!("{count} {name}"));
    let line = div().flex().items_center().gap(u(8.0)).font_weight(FontWeight::SEMIBOLD);
    line.child(type_icon(type_id, 24.0)).child(text)
}

pub fn tooltip(simulation: &Simulation, slot: Slot) -> Option<Div> {
    let content = simulation.content(slot)?;
    let (rack, _) = Rack::of(slot)?;
    let charge = content.charge.map(|charge| type_line(simulation.game(), charge, simulation.charges_in(slot)));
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
    Some(type_tooltip(simulation.game(), content.type_id).children(charge).child(status))
}
