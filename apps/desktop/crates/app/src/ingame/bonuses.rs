//! What EVE shows when hovering a ship: its name and its bonuses.

use fitting::{Bonus, Span};
use gpui::{
    AnyElement, App, Div, Entity, FontStyle, FontWeight, HighlightStyle, StyledText, UnderlineStyle, Window, div,
    prelude::*, px, relative, rgb,
};

use crate::{data::Data, session::Session, theme, ui::u};

const HEADER: u32 = 0x5499c3;
const VALUE: u32 = 0xd0efff;

/// For `tip_with`.
pub fn content(session: &Entity<Session>, type_id: i32) -> impl Fn(&mut Window, &mut App) -> AnyElement + use<> {
    let session = session.clone();
    move |_, cx| {
        let shown = session.read(cx).data().map(|data| tooltip(data, type_id));
        shown.unwrap_or_else(div).into_any_element()
    }
}

fn tooltip(data: &Data, type_id: i32) -> Div {
    let sections = data.texts.bonuses(&data.game, type_id);
    let values: Vec<&str> =
        sections.iter().flat_map(|section| &section.bonuses).map(|bonus| bonus.value.as_str()).collect();
    let name = data.game.type_name(type_id).unwrap_or("Unknown").to_owned();
    let column = div().flex().flex_col().gap(u(4.0)).line_height(relative(1.3)).text_color(rgb(theme::MUTED));
    column.child(div().text_color(rgb(theme::TEXT)).child(name)).children(sections.iter().flat_map(|section| {
        let header = div().mt(u(6.0)).font_weight(FontWeight::SEMIBOLD).text_color(rgb(HEADER));
        let rows = section.bonuses.iter().map(|bonus| row(bonus, &values));
        std::iter::once(header.child(section.title.clone())).chain(rows)
    }))
}

/// `values` are those of every row, which make the first column as wide as the widest.
fn row(bonus: &Bonus, values: &[&str]) -> Div {
    let sizing = values.iter().map(|&value| div().child(value.to_owned()));
    let value = div()
        .flex_none()
        .flex()
        .flex_col()
        .items_end()
        .whitespace_nowrap()
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(rgb(VALUE))
        .child(bonus.value.clone())
        .child(div().h_0().overflow_hidden().invisible().children(sizing));
    div().flex().items_start().gap(u(8.0)).child(value).child(div().flex_1().min_w_0().child(styled(&bonus.text)))
}

fn styled(spans: &[Span]) -> StyledText {
    let mut text = String::new();
    let mut highlights = Vec::new();
    for span in spans {
        let start = text.len();
        text.push_str(&span.text);
        if span.bold || span.italic || span.underline {
            let style = HighlightStyle {
                color: span.bold.then(|| rgb(theme::TEXT).into()),
                font_weight: span.bold.then_some(FontWeight::SEMIBOLD),
                font_style: span.italic.then_some(FontStyle::Italic),
                underline: span.underline.then(|| UnderlineStyle { thickness: px(1.0), ..Default::default() }),
                ..Default::default()
            };
            highlights.push((start..text.len(), style));
        }
    }
    StyledText::new(text).with_highlights(highlights)
}
