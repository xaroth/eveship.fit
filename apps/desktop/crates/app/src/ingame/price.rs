//! The estimated price below the statistics, which lists what it adds up while the pointer is on it or its list.

use std::sync::Arc;

use fitting::Game;
use fitting::format::{Rounding, number};
use gpui::{AnyElement, Div, FontWeight, IntoElement, div, prelude::*, rgb};
use online::{Change, FitPrice, PriceItem};

use crate::{
    theme,
    ui::{texture, tip_list, type_icon, u},
};

pub fn price(price: Option<&FitPrice>, game: Option<&Arc<Game>>) -> impl IntoElement + use<> {
    let shown = price.zip(game).map(|(price, game)| {
        let (value, items, game) = (price.value, price.items.clone(), game.clone());
        let amount = div()
            .flex()
            .items_center()
            .gap(u(6.0))
            .when_some(price.change, |amount, change| {
                amount.text_color(rgb(if change == Change::Better { theme::GOOD } else { theme::BAD }))
            })
            .child(millions(value))
            .child(texture("eveicon/system_icons/market_details_16px", 16.0));
        tip_list("price", move |_, _| list(value, &items, &game), amount)
    });
    div().flex_none().flex().justify_end().items_center().h(u(20.0)).mt(u(4.0)).mr(u(13.0)).mb(u(9.0)).children(shown)
}

fn list(value: f64, items: &[PriceItem], game: &Game) -> AnyElement {
    let column = |cells: Vec<AnyElement>| div().flex().flex_col().gap(u(4.0)).children(cells);
    let cell = || div().h(u(24.0)).flex().items_center();
    let right = |text: String| cell().justify_end().child(text).into_any_element();
    let columns: [Div; 4] = [
        column(items.iter().map(|item| type_icon(item.type_id, 24.0).into_any_element()).collect()),
        column(
            items
                .iter()
                .map(|item| {
                    let name = game.type_name(item.type_id).unwrap_or_default().to_owned();
                    cell().child(name).into_any_element()
                })
                .collect(),
        )
        .flex_1(),
        column(items.iter().map(|item| right(format!("{}x", item.quantity))).collect()),
        column(
            items
                .iter()
                .map(|item| {
                    right(item.price.map_or("\u{2013}".to_owned(), |price| isk(price * f64::from(item.quantity))))
                })
                .collect(),
        ),
    ];
    let total = div()
        .flex()
        .justify_between()
        .gap(u(12.0))
        .pb(u(6.0))
        .border_b_1()
        .border_color(rgb(theme::BORDER))
        .font_weight(FontWeight::SEMIBOLD)
        .child("Total Estimated Price:")
        .child(millions(value));
    div()
        .flex()
        .flex_col()
        .gap(u(4.0))
        .whitespace_nowrap()
        .child(total)
        .child(div().flex().gap(u(12.0)).children(columns))
        .into_any_element()
}

fn isk(isk: f64) -> String {
    if isk < 1_000_000.0 { format!("{} ISK", number(isk, 0, Rounding::Nearest)) } else { millions(isk) }
}

fn millions(isk: f64) -> String {
    format!("{}M ISK", number(isk / 1_000_000.0, 1, Rounding::Nearest))
}
