//! The tab with the mutaplasmid, the drones of a row and a slider for each attribute.

use fitting::{Game, MutationRange, MutationRoll, RollKind, format::short};
use gpui::{
    AnyElement, ClickEvent, Context, Div, IntoElement, KeyDownEvent, SharedString, Stateful, StyleRefinement, Window,
    div, linear_color_stop, linear_gradient, prelude::*, relative, rgb,
};
use gpui_base::slider::{Slider, SliderEvent, SliderIndicator, SliderState, SliderTrack};

use super::{Card, INNER, Shown, Slide, Sliding};
use crate::{
    textures::{Paint, Source},
    theme,
    ui::{Entry, Reach, icon, outline, tip, u},
};

/// The widths of the value and change columns, and the gap between columns.
const VALUE: f32 = 84.0;
const CHANGE: f32 = 44.0;
const GAP: f32 = 8.0;
const CHIP: f32 = 68.0;
const CHIP_GAP: f32 = 4.0;
const THUMB: (f32, f32) = (8.0, 14.0);

/// How much the value differs from the base, and whether that is good.
fn change_text(base: f64, value: f64, high_is_good: bool) -> (String, u32) {
    let change = if base == 0.0 { 0.0 } else { value / base - 1.0 };
    let percent = short(change.abs() * 100.0, 1);
    if percent == "0" {
        return ("0%".to_owned(), theme::MUTED);
    }
    let sign = if change > 0.0 { '+' } else { '-' };
    let colour = if (change > 0.0) == high_is_good { theme::GOOD } else { theme::BAD };
    (format!("{sign}{percent}%"), colour)
}

/// From one end over the middle at `at` to the other.
pub(super) fn gradient(low: u32, high: u32, at: f32) -> Div {
    let half = |from: u32, from_alpha: f32, to: u32, to_alpha: f32| {
        linear_gradient(
            90.0,
            linear_color_stop(theme::alpha(from, from_alpha), 0.0),
            linear_color_stop(theme::alpha(to, to_alpha), 1.0),
        )
    };
    let middle = theme::RESISTANCE;
    div()
        .size_full()
        .flex()
        .child(div().h_full().w(relative(at)).bg(half(low, 0.6, middle, 1.0)))
        .child(div().h_full().flex_1().bg(half(middle, 1.0, high, 0.6)))
}

/// The website's die, which is an image of its own there.
fn dice() -> Div {
    let dot =
        |at: f32| div().absolute().left(u(at - 1.3)).top(u(at - 1.3)).size(u(2.6)).rounded_full().bg(rgb(theme::TEXT));
    let face = div().absolute().left(u(1.0)).top(u(1.0)).size(u(14.0)).rounded(u(3.0)).border_1();
    div().relative().size(u(16.0)).child(face.border_color(rgb(theme::TEXT))).children([5.0, 8.0, 11.0].map(dot))
}

impl Card {
    pub(super) fn attributes(
        &mut self,
        game: &std::sync::Arc<Game>,
        shown: &Shown,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Div {
        let ranges = game.mutation_ranges(shown.roll.base, shown.roll.mutaplasmid);
        self.set_sliders(&ranges, &shown.roll, window, cx);
        let stats = ranges.iter().zip(&self.sliders).enumerate().map(|(index, (&range, slide))| {
            let keys = cx.listener(move |this, event, _, cx| this.slide_by_key(range, event, cx));
            let track = div().id(("slider", index)).track_focus(&slide.focus).focus_visible(outline).on_key_down(keys);
            stat(game, &range, slide, &shown.roll, track)
        });
        let stats: Vec<Div> = stats.collect();
        div()
            .child(self.toolbar(game, shown, cx))
            .children(self.chips(game, shown, cx))
            .child(div().flex().flex_col().gap(u(4.0)).text_size(u(11.0)).children(stats))
    }

    /// A slider for each range, which a change of mutaplasmid replaces.
    fn set_sliders(
        &mut self,
        ranges: &[MutationRange],
        roll: &MutationRoll,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let key = |range: &MutationRange| (range.attribute_id, (range.min as f32, range.max as f32));
        if !ranges.iter().map(key).eq(self.sliders.iter().map(|slide| (slide.attribute, slide.range))) {
            self.sliders = ranges.iter().map(|range| Self::slider(*range, window, cx)).collect();
        }
        for (range, slide) in ranges.iter().zip(&self.sliders) {
            let value = roll.attributes.get(&range.attribute_id).copied().unwrap_or(range.base) as f32;
            if slide.state.read(cx).value().end() != value {
                slide.state.update(cx, |state, cx| state.set_value(value, window, cx));
            }
        }
    }

    fn slider(range: MutationRange, window: &mut Window, cx: &mut Context<Self>) -> Slide {
        let (min, max) = (range.min as f32, range.max as f32);
        // Any value, as far as the pointer can tell.
        let state = cx.new(|_| SliderState::new().min(min).max(max).step(0.0));
        let events = cx.subscribe(&state, move |this, _, event, cx| match event {
            SliderEvent::Change(value) => this.slide(range, f64::from(value.end()), cx),
            SliderEvent::Release(_) => this.release(cx),
        });
        // As the website, what the keys moved is taken once they leave.
        let focus = cx.focus_handle().tab_index(0).tab_stop(true);
        let blur = cx.on_blur(&focus, window, |this, _, cx| this.release(cx));
        Slide { attribute: range.attribute_id, range: (min, max), state, focus, _events: events, _blur: blur }
    }

    /// Arrows move by a hundredth of the range, as those of the website's slider.
    fn slide_by_key(&mut self, range: MutationRange, event: &KeyDownEvent, cx: &mut Context<Self>) {
        let state = self.sliders.iter().find(|slide| slide.attribute == range.attribute_id);
        let Some(value) = state.map(|slide| f64::from(slide.state.read(cx).value().end())) else { return };
        let step = (range.max - range.min) / 100.0;
        let value = match event.keystroke.key.as_str() {
            "left" | "down" => value - step,
            "right" | "up" => value + step,
            "home" => range.min,
            "end" => range.max,
            _ => return,
        };
        cx.stop_propagation();
        self.slide(range, value, cx);
    }

    /// Previews the value until the slider is let go.
    fn slide(&mut self, range: MutationRange, value: f64, cx: &mut Context<Self>) {
        let session = self.shared.session.clone();
        let Some(mutaplasmid) = session.read(cx).simulation().and_then(|current| self.shown(current)) else { return };
        let mutaplasmid = mutaplasmid.roll.mutaplasmid;
        let sliding = Sliding { attribute: range.attribute_id, value: range.clamp(value), mutaplasmid };
        self.sliding = Some(sliding);
        session.update(cx, |session, cx| session.preview(|current| self.changed(current, &with_value(sliding)), cx));
        cx.notify();
    }

    fn release(&mut self, cx: &mut Context<Self>) {
        if let Some(sliding) = self.sliding {
            self.commit(sliding.mutaplasmid, with_value(sliding), cx);
        }
    }

    fn reroll(&mut self, kind: RollKind, roll: &MutationRoll, cx: &mut Context<Self>) {
        let (base, mutaplasmid) = (roll.base, roll.mutaplasmid);
        self.commit(mutaplasmid, move |game, _| game.roll_mutation(base, mutaplasmid, kind), cx);
    }

    fn toolbar(&mut self, game: &std::sync::Arc<Game>, shown: &Shown, cx: &mut Context<Self>) -> Div {
        let button = |id: &'static str, hovered_text: u32| {
            let lit = move |style: StyleRefinement| {
                let style = style.bg(rgb(theme::BUTTON_ACTIVE)).border_color(rgb(theme::BUTTON_ACTIVE_EDGE));
                style.text_color(rgb(hovered_text))
            };
            div()
                .id(id)
                .tab_index(0)
                .focus_visible(lit)
                .flex_none()
                .flex()
                .items_center()
                .justify_center()
                // As high as the box of the picker.
                .h(u(30.0))
                .bg(rgb(theme::BUTTON))
                .border_color(rgb(theme::BUTTON_EDGE))
                .hover(lit)
        };
        let roll = shown.roll.clone();
        let random = button("roll", theme::TEXT)
            .w(u(30.0))
            .border_1()
            .on_click(cx.listener(move |this, _, _, cx| this.reroll(RollKind::Random, &roll, cx)))
            .child(dice());
        let drones = shown.drones.as_ref().map(|drones| drones.rolls.len()).filter(|&count| count > 1);
        let roll = shown.roll.clone();
        let more = button("more-rolls", theme::TEXT)
            .px(u(5.0))
            .border_1()
            .border_l_0()
            .text_size(u(10.0))
            .text_color(rgb(theme::MUTED))
            .on_click(cx.listener(move |this, event, _, cx| this.more(&roll, drones, event, cx)))
            .child("▾");
        div()
            .relative()
            .flex()
            .gap(u(6.0))
            .child(self.picker(game, &shown.roll, cx))
            .child(div().flex_none().flex().child(tip("roll-tip", "Roll", random)).child(more))
    }

    fn more(&mut self, roll: &MutationRoll, drones: Option<usize>, event: &ClickEvent, cx: &mut Context<Self>) {
        let entry = |label, kind| {
            let (this, roll) = (cx.entity(), roll.clone());
            Entry::new(label, move |_, cx| this.update(cx, |this, cx| this.reroll(kind, &roll, cx)))
        };
        let mut entries = vec![entry("Best Roll", RollKind::Best), entry("Worst Roll", RollKind::Worst)];
        if let Some(count) = drones {
            let label = "Set All Drones to Selected";
            let (this, roll) = (cx.entity(), roll.clone());
            entries.push(if self.selected(count).len() > 1 {
                Entry::disabled(label)
            } else {
                Entry::new(label, move |_, cx| this.update(cx, |this, cx| this.set_all(&roll, cx)))
            });
        }
        let at = event.position();
        self.shared.overlays.update(cx, |overlays, cx| overlays.open_menu(at, entries, cx));
    }

    fn set_all(&mut self, roll: &MutationRoll, cx: &mut Context<Self>) {
        let super::Mutating::Drones(base) = self.asked.target else { return };
        self.shared.session.clone().update(cx, |session, cx| {
            session.edit(
                |current| {
                    let count = current.game().mutated_drones(current.fit(), base)?.rolls.len();
                    current.with_mutated_drones(base, &vec![roll.clone(); count])
                },
                cx,
            );
        });
    }

    /// One drone of a row each, with how it rolled the stat that matters most.
    fn chips(&self, game: &Game, shown: &Shown, cx: &Context<Self>) -> Option<AnyElement> {
        let drones = shown.drones.as_ref().filter(|drones| drones.rolls.len() > 1)?;
        let count = drones.rolls.len();
        let selected = self.selected(count);
        // As the columns of the website, which share the width when there are few.
        let columns = count.min(((INNER + CHIP_GAP) / (CHIP + CHIP_GAP)) as usize);
        let width = (INNER - CHIP_GAP * (columns - 1) as f32) / columns as f32;
        let chips = drones.rolls.iter().enumerate().map(|(index, roll)| {
            let range = game.headline_range(roll);
            let (text, colour, share) = range.map_or_else(
                || ("0%".to_owned(), theme::MUTED, 0.0),
                |range| {
                    let value = roll.attributes.get(&range.attribute_id).copied().unwrap_or(range.base);
                    let (text, colour) = change_text(range.base, value, range.high_is_good);
                    let span = range.max - range.min;
                    let share = if span > 0.0 { (value - range.min) / span } else { 0.0 };
                    (text, colour, share as f32)
                },
            );
            let pressed = selected.contains(&index);
            let launched = index < drones.active;
            let bar = div().w_full().h(u(3.0)).bg(rgb(theme::INPUT));
            let chip = div()
                .id(("drone-chip", index))
                .reach()
                .w(u(width))
                .flex()
                .flex_col()
                .items_center()
                .gap(u(2.0))
                .p(u(if pressed { 3.0 } else { 4.0 }))
                .bg(rgb(theme::BUTTON))
                .border_color(rgb(if pressed { theme::BUTTON_ACTIVE_EDGE } else { theme::BUTTON_EDGE }))
                .map(|chip| if pressed { chip.border_2() } else { chip.border_1() })
                .text_size(u(11.0))
                .text_color(rgb(if launched { theme::TEXT } else { theme::MUTED }))
                .on_click(cx.listener(move |this, event: &ClickEvent, _, cx| {
                    let held = event.modifiers();
                    this.select(index, count, held.control || held.platform || held.shift);
                    cx.notify();
                }))
                .child(format!("Drone {}", index + 1))
                .child(div().text_color(rgb(colour)).child(text))
                .child(bar.child(div().h_full().w(relative(share)).bg(rgb(theme::BUTTON_ACTIVE_EDGE))));
            let title: SharedString = "Click for only this drone, Ctrl+click to add or remove it".into();
            tip(("drone-chip-tip", index), title, chip)
        });
        let list = div().id("drone-chips").max_h(u(128.0)).overflow_y_scroll();
        Some(list.child(div().flex().flex_wrap().gap(u(CHIP_GAP)).children(chips)).into_any_element())
    }
}

fn with_value(sliding: Sliding) -> impl Fn(&Game, &MutationRoll) -> MutationRoll {
    move |_, before| {
        let mut roll = MutationRoll { mutaplasmid: sliding.mutaplasmid, ..before.clone() };
        roll.attributes.insert(sliding.attribute, sliding.value);
        roll
    }
}

fn stat(game: &Game, range: &MutationRange, slide: &Slide, roll: &MutationRoll, keys: Stateful<Div>) -> Div {
    let value = roll.attributes.get(&range.attribute_id).copied().unwrap_or(range.base);
    let span = range.max - range.min;
    let share = |value: f64| if span == 0.0 { 0.5 } else { ((value - range.min) / span) as f32 };
    let (low, high) = if range.high_is_good { (theme::BAD, theme::GOOD) } else { (theme::GOOD, theme::BAD) };
    let (text, colour) = change_text(range.base, value, range.high_is_good);
    // Of the columns that share what the last two leave.
    let rest = INNER - VALUE - CHANGE - 3.0 * GAP;
    let name = div()
        .w(u(rest * 1.2 / 2.2))
        .flex()
        .items_center()
        .gap(u(6.0))
        .child(icon(Source::Attribute(range.attribute_id), 16.0, Paint::Plain))
        .child(div().min_w_0().truncate().child(game.attribute_label(range.attribute_id)));
    let thumb = div()
        .absolute()
        .top(u(3.0))
        .left(relative(share(value)))
        .ml(u(-THUMB.0 / 2.0))
        .w(u(THUMB.0))
        .h(u(THUMB.1))
        .bg(rgb(theme::TEXT))
        .border_1()
        .border_color(rgb(theme::BACKGROUND));
    let track = SliderTrack::new(&slide.state)
        .relative()
        .w_full()
        .h(u(20.0))
        .cursor_pointer()
        .child(div().absolute().left_0().top(u(8.0)).w_full().h(u(4.0)).child(gradient(low, high, share(range.base))))
        // The thumb stays within the track, as that of the browser does.
        .child(
            // What the pointer maps to: where the middle of the thumb can be.
            SliderIndicator::new(&slide.state)
                .absolute()
                .left(u(THUMB.0 / 2.0))
                .right(u(THUMB.0 / 2.0))
                .top_0()
                .h_full()
                .child(thumb),
        )
        .child(
            div().absolute().left(relative(share(range.base))).top(u(3.0)).w(u(1.0)).h(u(14.0)).bg(rgb(theme::TEXT)),
        );
    div()
        .flex()
        .items_center()
        .gap(u(GAP))
        .child(name)
        .child(keys.w(u(rest / 2.2)).child(Slider::new(&slide.state).w_full().child(track)))
        .child(
            div()
                .w(u(VALUE))
                .flex()
                .justify_end()
                .whitespace_nowrap()
                .child(game.format_attribute(range.attribute_id, value)),
        )
        .child(div().w(u(CHANGE)).flex().justify_end().text_color(rgb(colour)).child(text))
}
