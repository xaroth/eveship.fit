//! What the tooltips of modules, drones and fighters are made of.

use fitting::{Game, Line, Simulation, Slot, State};
use gpui::{Div, FontWeight, div, prelude::*, rgb};

use crate::{
    textures::{Paint, Source},
    theme,
    ui::{icon, type_icon, u},
};

const ICON: f32 = 24.0;

/// Holds the rows of a tooltip.
pub fn tooltip() -> Div {
    div().flex().flex_col().gap(u(8.0))
}

pub fn type_row(game: &Game, type_id: i32, count: Option<String>) -> Div {
    let name = game.type_name(type_id).unwrap_or("Unknown");
    let text = match count {
        Some(count) => format!("{count} {name}"),
        None => name.to_owned(),
    };
    let row = div().flex().items_center().gap(u(8.0)).font_weight(FontWeight::SEMIBOLD);
    row.child(type_icon(type_id, ICON)).child(text)
}

/// A row without an icon, in line with the text of those with one.
fn iconless(text: String) -> Div {
    div().flex().items_center().min_h(u(ICON)).pl(u(32.0)).child(text)
}

pub fn mutated_from(game: &Game, base: i32) -> Option<Div> {
    let name = game.type_name(base)?;
    Some(iconless(format!("Mutated {name}")).text_color(rgb(theme::MUTED)))
}

fn attribute_icon(game: &Game, name: &str) -> impl IntoElement {
    icon(Source::Attribute(game.attribute_id(name).unwrap_or(0)), ICON, Paint::Plain)
}

fn line() -> Div {
    div().flex().items_center().gap(u(8.0))
}

fn block() -> Div {
    div().flex().flex_col().gap(u(4.0))
}

fn value(game: &Game, (name, text): (&str, String), gap: f32) -> Div {
    div().flex().items_center().gap(u(gap)).whitespace_nowrap().child(attribute_icon(game, name)).child(text)
}

pub fn row(game: &Game, shown: Line) -> Div {
    match shown {
        Line::Text { icon, rows } => line().child(attribute_icon(game, icon)).child(block().min_w_0().children(rows)),
        Line::Heading(text) => iconless(text),
        Line::Values { title, icon, values } => {
            let columns = div().flex().children(values.into_iter().map(|one| value(game, one, 0.0).flex_1()));
            let values = match icon {
                Some(icon) => line().child(attribute_icon(game, icon)).child(columns.flex_1()),
                None => columns.pl(u(27.0)),
            };
            block().children(title.map(iconless)).child(values)
        }
        Line::Bonuses { title, bonuses } => {
            let bonuses = bonuses.into_iter().map(|one| value(game, one, 4.0));
            block().child(title).child(line().gap(u(12.0)).children(bonuses))
        }
        Line::Info(text) => {
            let info = Source::Ui("eveicon/control_icons/show_info_16px");
            let info = div().flex_none().m(u(4.0)).child(icon(info, 16.0, Paint::Tint(theme::BUTTON_ACTIVE_EDGE)));
            line().child(info).child(div().min_w_0().child(text))
        }
    }
}

/// The drone at a place in the fit.
pub fn drone(simulation: &Simulation, index: usize) -> Div {
    let Some(item) = simulation.fit().items.get(index) else { return div() };
    let game = simulation.game();
    let base = item.mutation.as_ref().and_then(|mutation| mutated_from(game, mutation.base));
    let lines = simulation.drone_lines(index).into_iter().map(|one| row(game, one));
    tooltip().child(type_row(game, item.type_id, None)).children(base).children(lines)
}

/// The squadron in a tube.
pub fn squadron(simulation: &Simulation, tube: u8) -> Option<Div> {
    let items = &simulation.fit().items;
    let index = items.iter().position(|item| item.slot == Slot::FighterTube(tube))?;
    let item = &items[index];
    let game = simulation.game();
    let count = (item.quantity > 1).then(|| format!("{}x", item.quantity));
    let lines = simulation.fighter_lines(index).into_iter().map(|one| row(game, one));
    Some(tooltip().child(type_row(game, item.type_id, count)).children(lines))
}

/// The drone of a row in the bay that is shown: one in space, if any is.
pub fn shown_drone(simulation: &Simulation, at: usize) -> usize {
    let items = &simulation.fit().items;
    let base = |index: usize| items[index].mutation.as_ref().map(|mutation| mutation.base);
    let same = |index: usize| match base(at) {
        None => base(index).is_none() && items[index].type_id == items[at].type_id,
        mutated => base(index) == mutated,
    };
    (0..items.len())
        .find(|&index| items[index].slot == Slot::DroneBay && items[index].state == State::Active && same(index))
        .unwrap_or(at)
}
