//! The dropdown of mutaplasmids, with a chart of how far the one pointed at rolls each stat.

use fitting::{Game, MutationRange, MutationRoll, format::short};
use gpui::{Context, Div, KeyDownEvent, canvas, deferred, div, prelude::*, relative, rgb};

use super::{Card, attributes::gradient};
use crate::{theme, ui::u};

/// The names without the words they all have, like "Large Shield Extender Mutaplasmid".
fn short_names(names: &[&str]) -> Vec<String> {
    let words: Vec<Vec<&str>> = names.iter().map(|name| name.split(' ').collect()).collect();
    let Some(first) = words.first() else { return Vec::new() };
    let is_shared = |word: &&str| match words.len() {
        1 => *word == "Mutaplasmid",
        _ => first.contains(word) && words.iter().all(|name| name.contains(word)),
    };
    let short: Vec<String> = words
        .iter()
        .map(|name| name.iter().copied().filter(|word| !is_shared(word)).collect::<Vec<_>>().join(" "))
        .collect();
    if words.len() == 1 || short.iter().all(|name| !name.is_empty()) {
        short
    } else {
        names.iter().map(|&name| name.to_owned()).collect()
    }
}

/// The least and most a range multiplies the base by.
fn ends(range: &MutationRange) -> (f64, f64) {
    let ratio = |value| ratio(range, value);
    let (a, b) = (ratio(range.min), ratio(range.max));
    (a.min(b), a.max(b))
}

fn ratio(range: &MutationRange, value: f64) -> f64 {
    if range.base == 0.0 { 1.0 } else { value / range.base }
}

fn percent(value: f64) -> String {
    let sign = if value > 1.0 {
        "+"
    } else if value < 1.0 {
        "−"
    } else {
        ""
    };
    format!("{sign}{}%", short((value - 1.0).abs() * 100.0, 0))
}

impl Card {
    pub(super) fn picker(&mut self, game: &Game, roll: &MutationRoll, cx: &mut Context<Self>) -> Div {
        let mutaplasmids = game.mutaplasmids_of(roll.base);
        let names: Vec<&str> = mutaplasmids.iter().map(|&one| game.type_name(one).unwrap_or("Unknown")).collect();
        let names = short_names(&names);
        let selected = mutaplasmids.iter().position(|&one| one == roll.mutaplasmid);
        let current = roll.mutaplasmid;
        let select = div()
            .id("mutaplasmid")
            .tab_index(0)
            .focus_visible(|style| style.border_color(rgb(theme::MUTED)))
            .on_key_down(cx.listener(move |this, event: &KeyDownEvent, _, cx| {
                if this.picking.is_none() && matches!(event.keystroke.key.as_str(), "up" | "down") {
                    this.picking = Some(current);
                    cx.stop_propagation();
                    cx.notify();
                }
            }))
            .size_full()
            .flex()
            .items_center()
            .gap(u(8.0))
            .px(u(8.0))
            .py(u(5.0))
            .bg(rgb(theme::INPUT))
            .border_1()
            .border_color(rgb(if self.picking.is_some() { theme::MUTED } else { theme::INPUT_BORDER }))
            .hover(|style| style.border_color(rgb(theme::MUTED)))
            .on_click(cx.listener(move |this, _, _, cx| {
                this.picking = this.picking.is_none().then_some(current);
                cx.notify();
            }))
            .child(div().flex_1().children(selected.map(|at| names[at].clone())))
            .child(div().text_color(rgb(theme::MUTED)).child("▾"));
        let menu = self.picking.map(|active| {
            let options = mutaplasmids.iter().zip(&names).enumerate().map(|(index, (&mutaplasmid, name))| {
                div()
                    .id(("mutaplasmid-option", index))
                    .relative()
                    .px(u(10.0))
                    .py(u(5.0))
                    .whitespace_nowrap()
                    .when(mutaplasmid == active, |option| option.bg(rgb(theme::MENU_HOVER)))
                    .when(mutaplasmid == current, |option| {
                        let bar = div().absolute().left_0().top_0().h_full().w(u(2.0));
                        option.child(bar.bg(rgb(theme::BUTTON_ACTIVE_EDGE)))
                    })
                    .on_mouse_move(cx.listener(move |this, _, _, cx| {
                        if this.picking.is_some_and(|active| active != mutaplasmid) {
                            this.picking = Some(mutaplasmid);
                            cx.notify();
                        }
                    }))
                    .on_click(cx.listener(move |this, _, _, cx| this.choose(mutaplasmid, cx)))
                    .child(name.clone())
            });
            let shown = mutaplasmids.iter().position(|&one| one == active).map(|at| names[at].clone());
            let list = self.list.clone();
            let measure = canvas(move |bounds, _, _| list.set(bounds), |_, (), _, _| {});
            let menu = div()
                .occlude()
                .relative()
                .size_full()
                .flex()
                .items_start()
                .bg(rgb(theme::MENU))
                .border_1()
                .border_color(rgb(theme::BORDER))
                .shadow_lg()
                .child(measure.absolute().top_0().left_0().size_full())
                .child(
                    div().flex_none().py(u(4.0)).border_r_1().border_color(rgb(theme::INPUT_BORDER)).children(options),
                )
                .child(chart(game, &mutaplasmids, active, roll).children(
                    shown.map(|name| div().absolute().left(u(10.0)).top(u(8.0)).text_size(u(11.0)).child(name)),
                ));
            let place = div().absolute().left_0().right_0().top(relative(1.0)).pt(u(2.0)).child(menu);
            deferred(place).with_priority(2)
        });
        div().flex_1().min_w_0().child(select).children(menu)
    }

    fn choose(&mut self, mutaplasmid: i32, cx: &mut Context<Self>) {
        self.picking = None;
        self.commit(mutaplasmid, move |game, before| game.with_mutaplasmid(before, mutaplasmid), cx);
    }

    /// Arrows walk the open list, and enter picks.
    pub(super) fn pick_by_key(&mut self, event: &KeyDownEvent, cx: &mut Context<Self>) {
        let Some(active) = self.picking else { return };
        let session = self.shared.session.read(cx);
        let Some((current, shown)) = session.simulation().and_then(|current| Some((current, self.shown(current)?)))
        else {
            return;
        };
        let mutaplasmids = current.game().mutaplasmids_of(shown.roll.base);
        let at = mutaplasmids.iter().position(|&one| one == active).unwrap_or(0);
        let to = |at: usize| mutaplasmids.get(at.min(mutaplasmids.len().saturating_sub(1))).copied();
        match event.keystroke.key.as_str() {
            "up" => self.picking = to(at.saturating_sub(1)),
            "down" => self.picking = to(at + 1),
            "enter" | "space" => self.choose(active, cx),
            _ => return,
        }
        cx.stop_propagation();
        cx.notify();
    }
}

/// Each stat's range under one mutaplasmid, the widest one's behind it, and the roll.
fn chart(game: &Game, mutaplasmids: &[i32], shown: i32, roll: &MutationRoll) -> Div {
    let ranges = |mutaplasmid| game.mutation_ranges(roll.base, mutaplasmid);
    let (low, high) =
        mutaplasmids.iter().flat_map(|&one| ranges(one)).fold((1.0_f64, 1.0_f64), |(low, high), range| {
            let (from, to) = ends(&range);
            (low.min(from), high.max(to))
        });
    let width = if high > low { high - low } else { 1.0 };
    let at = move |value: f64| ((value - low) / width) as f32;
    let widest = mutaplasmids.last().copied().unwrap_or(shown);
    let behind = ranges(widest);
    let rows = ranges(shown).into_iter().map(|range| {
        let (from, to) = ends(&range);
        // Whether a bigger multiplier makes the stat better.
        let up_is_good = range.high_is_good == (range.base >= 0.0);
        let (low, high) = if up_is_good { (theme::BAD, theme::GOOD) } else { (theme::GOOD, theme::BAD) };
        let neutral = if to > from { ((1.0 - from) / (to - from)).clamp(0.0, 1.0) as f32 } else { 0.5 };
        let span = |from: f64, to: f64| div().absolute().left(relative(at(from))).w(relative(at(to) - at(from)));
        let widest_range = behind.iter().find(|one| one.attribute_id == range.attribute_id).filter(|_| shown != widest);
        let bar = div()
            .relative()
            .h(u(12.0))
            .bg(rgb(theme::INPUT))
            .children(widest_range.map(|range| {
                let (from, to) = ends(range);
                span(from, to).top_0().h_full().bg(theme::alpha(0xffffff, 0.08))
            }))
            .child(span(from, to).top(u(2.0)).h(u(8.0)).child(gradient(low, high, neutral)))
            .child(
                div()
                    .absolute()
                    .left(relative(at(1.0)))
                    .top(u(-1.0))
                    .h(u(14.0))
                    .w(u(1.0))
                    .bg(theme::alpha(theme::TEXT, 0.8)),
            )
            .children(roll.attributes.get(&range.attribute_id).map(|&value| {
                div()
                    .absolute()
                    .left(relative(at(ratio(&range, value))))
                    .top(u(1.0))
                    .ml(u(-3.0))
                    .w(u(6.0))
                    .h(u(10.0))
                    .bg(rgb(theme::TEXT))
                    .border_1()
                    .border_color(rgb(theme::BACKGROUND))
            }));
        let name = div().truncate().text_color(rgb(theme::MUTED)).child(game.attribute_label(range.attribute_id));
        div().flex().flex_col().gap(u(2.0)).child(name).child(bar)
    });
    let axis = div()
        .flex()
        .justify_between()
        .text_size(u(9.0))
        .text_color(rgb(theme::MUTED))
        .child(percent(low))
        .child("base")
        .child(percent(high));
    div()
        .relative()
        .flex_1()
        .min_w(u(240.0))
        .flex()
        .flex_col()
        .gap(u(7.0))
        .px(u(10.0))
        .pb(u(6.0))
        // Below the name of the mutaplasmid.
        .pt(u(30.0))
        .text_size(u(10.0))
        .children(rows)
        .child(axis)
}
