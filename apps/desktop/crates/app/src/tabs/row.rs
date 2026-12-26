//! The row of tabs above a layout.

use fitting::Fit;
use gpui::{
    App, ClickEvent, Context, DragMoveEvent, IntoElement, PathBuilder, Pixels, Point, Render, SharedString, Window,
    canvas, div, point, prelude::*, px, rgb,
};

use super::Tabs;
use crate::{
    layout::Shared,
    textures::{Paint, Source},
    theme,
    ui::{Entry, Place, icon, measure, texture, u},
};

const TAB: f32 = 28.0;
const ABOVE: f32 = 8.0;
/// What a layout has less of the window, in EVE's pixels.
pub const HEIGHT: f32 = ABOVE + TAB;
/// Of the row, as the item browser is from the edge of the window.
const MARGIN: f32 = 15.0;
const GAP: f32 = 4.0;
/// Of the corners at the ends of the row.
const CUT: f32 = 8.0;
const PADDING: f32 = 4.0;
const ICON: f32 = 20.0;
const ICON_GAP: f32 = 6.0;
const CLOSE: f32 = 16.0;
/// What a tab has around its name.
const AROUND: f32 = PADDING + ICON + ICON_GAP + PADDING + CLOSE + PADDING;
const WIDEST: f32 = 192.0;
const NARROWEST: f32 = 128.0;
/// Of the tab that lists what is not in the row.
const MORE: f32 = 44.0;
const CAPSULE: i32 = 670;

/// The tabs in the row, by their place and with their width; the rest go in the list.
fn arrange(needs: &[f32], active: usize, room: f32) -> Vec<(usize, f32)> {
    let mut needs: Vec<f32> = needs.iter().map(|need| need.min(WIDEST)).collect();
    let all = needs.clone();
    needs.sort_by(f32::total_cmp);
    // The most each can have, once those that need less have what they need.
    let mut left = room - GAP * needs.len() as f32;
    let mut most = WIDEST;
    for (index, need) in needs.iter().enumerate() {
        let share = (left / (needs.len() - index) as f32).floor();
        if *need > share {
            most = share;
            break;
        }
        left -= need;
    }
    if most >= NARROWEST {
        return all.iter().map(|need| need.min(most)).enumerate().collect();
    }

    let mut left = room - MORE - GAP - all[active].min(NARROWEST) - GAP;
    let mut full = false;
    let widths = all.iter().map(|need| need.min(NARROWEST)).enumerate();
    widths
        .filter(|&(index, width)| {
            if index == active {
                return true;
            }
            left -= width + GAP;
            full |= left < 0.0;
            !full
        })
        .collect()
}

fn name(fit: Option<&Fit>, ship: Option<&str>) -> SharedString {
    let Some(fit) = fit else { return "Empty Fit".into() };
    // On one line, whatever an import has in it.
    let words: Vec<&str> = fit.name.as_deref().unwrap_or_default().split_whitespace().collect();
    if words.is_empty() { format!("Unnamed {}", ship.unwrap_or("Unknown")).into() } else { words.join(" ").into() }
}

struct Label {
    id: usize,
    name: SharedString,
    ship: i32,
    unsaved: bool,
}

/// A tab that the pointer carries.
#[derive(Clone)]
struct Dragged {
    id: usize,
    name: SharedString,
    ship: i32,
}

impl Render for Dragged {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        content(self.ship, self.name.clone()).max_w(u(WIDEST)).pr(u(PADDING)).bg(rgb(theme::TAB_HOVER)).opacity(0.85)
    }
}

pub struct Row {
    shared: Shared,
    labels: Vec<Label>,
    /// Of the session, when the labels were made.
    revision: Option<u64>,
    /// Those in the row as last drawn: their place among all, and from where to where they are.
    drawn: Vec<(usize, f32, f32)>,
    /// Where the tab that is carried would go: among all, and in the row.
    onto: Option<(usize, f32)>,
    more: Place,
    /// The list was open when the pointer went down.
    was_open: bool,
}

impl Row {
    pub fn new(shared: Shared, cx: &mut Context<Self>) -> Self {
        cx.observe(&shared.session, |_, _, cx| cx.notify()).detach();
        Self {
            shared,
            labels: Vec::new(),
            revision: None,
            drawn: Vec::new(),
            onto: None,
            more: Place::default(),
            was_open: false,
        }
    }

    #[cfg(test)]
    pub fn drawn(&self) -> &[(usize, f32, f32)] {
        &self.drawn
    }

    fn label(&mut self, cx: &App) {
        let session = self.shared.session.read(cx);
        if self.revision.replace(session.revision()) == Some(session.revision()) {
            return;
        }
        let labels = session.tabs().all().iter().map(|tab| {
            let fit = tab.fit();
            let ship = fit.map_or(CAPSULE, |fit| fit.ship.type_id);
            Label {
                id: tab.id,
                name: name(fit, session.game().and_then(|game| game.type_name(ship))),
                ship,
                unsaved: fit.is_some_and(|fit| !session.saved().has(fit)),
            }
        });
        self.labels = labels.collect();
    }

    fn change(&self, change: impl FnOnce(&mut Tabs), cx: &mut App) {
        self.shared.session.update(cx, |session, cx| session.change_tabs(change, cx));
    }

    fn list(&self, hidden: &[usize], cx: &mut App) {
        let entries = hidden.iter().map(|&index| {
            let (label, session) = (&self.labels[index], self.shared.session.clone());
            let id = label.id;
            let show = move |_: &mut Window, cx: &mut App| {
                session.update(cx, |session, cx| session.change_tabs(|tabs| tabs.show(id), cx));
            };
            Entry::new(label.name.clone(), show).source(Source::Type(label.ship))
        });
        let (entries, at) = (entries.collect(), self.more.get().bottom_right());
        self.shared.overlays.update(cx, |overlays, cx| overlays.open_menu_left_of(at, entries, cx));
    }

    fn drag_over(&mut self, event: &DragMoveEvent<Dragged>, window: &Window, cx: &mut Context<Self>) {
        let at = event.event.position;
        let x = f32::from(at.x - event.bounds.left()) / f32::from(window.rem_size());
        let before = self.drawn.iter().take_while(|(_, left, right)| (left + right) / 2.0 < x).last();
        // After the one left of it, as some between two in the row can be in the list.
        let place = before.map_or((0, MARGIN - GAP), |&(index, _, right)| (index + 1, right));
        let onto = event.bounds.contains(&at).then_some(place);
        if onto != self.onto {
            self.onto = onto;
            cx.notify();
        }
    }

    fn drop(&mut self, id: usize, cx: &mut Context<Self>) {
        if let Some((to, _)) = self.onto.take() {
            self.change(|tabs| tabs.move_to(id, to), cx);
        }
    }

    fn tab(&self, label: &Label, width: f32, (is_first, active): (bool, bool), cx: &Context<Self>) -> impl IntoElement {
        let id = label.id;
        let group = SharedString::from(format!("tab-{id}"));
        let cross = div().when(!active || label.unsaved, |cross| {
            cross.invisible().group_hover(group.clone(), |style| style.visible())
        });
        let dot = label.unsaved.then(|| {
            let dot = div().absolute().size(u(6.0)).left(u(5.0)).top(u(5.0)).rounded_full().bg(rgb(theme::TEXT));
            dot.group_hover(group.clone(), |style| style.invisible())
        });
        let close = div()
            .id("close")
            .relative()
            .flex_none()
            .size(u(CLOSE))
            .flex()
            .items_center()
            .justify_center()
            .hover(|style| style.bg(theme::alpha(0xffffff, 0.15)))
            .on_click(cx.listener(move |this, _, _, cx| {
                cx.stop_propagation();
                this.change(|tabs| tabs.close(id), cx);
            }))
            .child(cross.child(texture("eveicon/system_icons/close_16px", 12.0)))
            .children(dot);
        let dragged = Dragged { id, name: label.name.clone(), ship: label.ship };
        div()
            .id(("tab", id))
            .group(group.clone())
            .relative()
            .flex_none()
            .w(u(width))
            .h(u(TAB))
            .pr(u(PADDING))
            .flex()
            .items_center()
            .on_click(cx.listener(move |this, _, _, cx| this.change(|tabs| tabs.show(id), cx)))
            .on_aux_click(cx.listener(move |this, event: &ClickEvent, _, cx| {
                if event.is_middle_click() {
                    this.change(|tabs| tabs.close(id), cx);
                }
            }))
            .on_drag(dragged, |dragged, _, _, cx| cx.new(|_| dragged.clone()))
            .child(plate(group, active, (is_first, false)))
            .child(content(label.ship, label.name.clone()).flex_1())
            .child(close)
    }

    /// At the right end of the row.
    fn button(&self, id: &'static str, width: f32, is_last: bool) -> gpui::Stateful<gpui::Div> {
        div()
            .id(id)
            .group(id)
            .relative()
            .flex_none()
            .w(u(width))
            .h(u(TAB))
            .flex()
            .items_center()
            .justify_center()
            .gap(u(4.0))
            .child(plate(id.into(), false, (false, is_last)))
    }
}

/// The ship and the name.
fn content(ship: i32, name: SharedString) -> gpui::Div {
    div()
        .relative()
        .min_w_0()
        .h(u(TAB))
        .px(u(PADDING))
        .flex()
        .items_center()
        .gap(u(ICON_GAP))
        .child(icon(Source::Type(ship), ICON, Paint::Plain))
        .child(div().min_w_0().truncate().child(name))
}

/// What is behind a tab, with its top left or top right corner cut.
fn plate(group: SharedString, active: bool, (left_cut, right_cut): (bool, bool)) -> impl IntoElement {
    let shape = canvas(
        |_, _, _| (),
        move |bounds, (), window, _| {
            let cut = |is_cut| if is_cut { window.rem_size() * CUT } else { px(0.0) };
            let (left_cut, right_cut) = (cut(left_cut), cut(right_cut));
            let (left, right, top) = (bounds.left(), bounds.right(), bounds.top());
            let corners: [Point<Pixels>; 6] = [
                point(left, top + left_cut),
                point(left + left_cut, top),
                point(right - right_cut, top),
                point(right, top + right_cut),
                bounds.bottom_right(),
                bounds.bottom_left(),
            ];
            let mut path = PathBuilder::fill();
            path.add_polygon(&corners, true);
            if let Ok(path) = path.build() {
                window.paint_path(path, window.text_style().color);
            }
        },
    );
    let colour = if active { theme::TAB_ACTIVE } else { theme::TAB };
    div()
        .absolute()
        .top_0()
        .left_0()
        .size_full()
        // Handed to the shape as that of its text, as only styles change on hover.
        .text_color(rgb(colour))
        .when(!active, |plate| plate.group_hover(group, |style| style.text_color(rgb(theme::TAB_HOVER))))
        .child(shape.size_full())
}

impl Render for Row {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.label(cx);
        let unit = window.rem_size();
        let (style, size) = (window.text_style(), u(13.0).to_pixels(unit));
        let needs = self.labels.iter().map(|label| {
            let run = style.to_run(label.name.len());
            let text = window.text_system().layout_line(label.name.clone(), size, &[run], None);
            (text.width / unit).ceil() + 1.0 + AROUND
        });
        let needs: Vec<f32> = needs.collect();
        let active = self.shared.session.read(cx).tabs().active().id;
        let active = self.labels.iter().position(|label| label.id == active).unwrap_or_default();
        let room = window.viewport_size().width / unit - 2.0 * MARGIN - TAB;
        let arranged = arrange(&needs, active, room);

        let mut left = MARGIN;
        self.drawn.clear();
        for &(index, width) in &arranged {
            self.drawn.push((index, left, left + width));
            left += width + GAP;
        }
        let tabs: Vec<_> = arranged
            .iter()
            .enumerate()
            .map(|(place, &(index, width))| self.tab(&self.labels[index], width, (place == 0, index == active), cx))
            .collect();
        let hidden: Vec<usize> =
            (0..self.labels.len()).filter(|index| arranged.iter().all(|(shown, _)| shown != index)).collect();
        let more = (!hidden.is_empty()).then(|| {
            self.button("more-tabs", MORE, false)
                .child(measure(&self.more))
                .child(div().relative().child(format!("+{}", hidden.len())))
                .child(div().relative().child(texture("shared/triangledown", 10.0)))
                .capture_any_mouse_down(
                    cx.listener(|this, _, _, cx| this.was_open = this.shared.overlays.read(cx).is_open()),
                )
                .on_click(cx.listener(move |this, _, _, cx| {
                    if !this.was_open {
                        this.list(&hidden, cx);
                    }
                }))
        });
        let add = self
            .button("new-tab", TAB, true)
            .on_click(cx.listener(|this, _, _, cx| this.change(Tabs::add, cx)))
            .child(div().relative().text_size(u(18.0)).child("+"));
        let mark = self.onto.filter(|_| cx.has_active_drag()).map(|(_, right)| {
            let mark = div().absolute().left(u(right + GAP / 2.0 - 1.0)).bottom_0();
            mark.w(u(2.0)).h(u(TAB)).bg(rgb(theme::BUTTON_ACTIVE_EDGE))
        });
        div()
            .id("tabs")
            .relative()
            .flex_none()
            .w_full()
            .h(u(HEIGHT))
            .px(u(MARGIN))
            .flex()
            .items_end()
            .gap(u(GAP))
            .overflow_hidden()
            // As a layout has behind its panels.
            .bg(theme::alpha(theme::SURFACE, 0.6))
            .on_drag_move(cx.listener(|this, event, window, cx| this.drag_over(event, window, cx)))
            .on_drop(cx.listener(|this, dragged: &Dragged, _, cx| this.drop(dragged.id, cx)))
            .children(tabs)
            .children(more)
            .child(add)
            .children(mark)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_a_tab() {
        let fit = |name: Option<&str>| Fit { name: name.map(str::to_owned), ..fitting::empty_fit(587) };
        let named = |found: Option<&str>| name(Some(&fit(found)), Some("Rifter"));
        assert_eq!(name(None, None), "Empty Fit");
        assert_eq!(named(Some("Solo\nkite ")), "Solo kite");
        for none in [None, Some(""), Some("  ")] {
            assert_eq!(named(none), "Unnamed Rifter");
        }
        assert_eq!(name(Some(&fit(None)), None), "Unnamed Unknown");
    }

    #[test]
    fn tabs_are_as_wide_as_they_need() {
        assert_eq!(arrange(&[90.0, 300.0, 150.0], 0, 1000.0), [(0, 90.0), (1, 192.0), (2, 150.0)]);
        // Exactly enough, with a gap after each.
        assert_eq!(arrange(&[192.0, 192.0], 0, 392.0), [(0, 192.0), (1, 192.0)]);
    }

    #[test]
    fn tabs_shrink_alike_and_leave_the_short_ones() {
        assert_eq!(arrange(&[90.0, 300.0, 150.0, 170.0], 1, 566.0), [(0, 90.0), (1, 155.0), (2, 150.0), (3, 155.0)]);
        assert_eq!(arrange(&[200.0; 4], 0, 4.0 * 132.0), [(0, 128.0), (1, 128.0), (2, 128.0), (3, 128.0)]);
    }

    #[test]
    fn what_does_not_fit_goes_in_the_list_but_never_the_active_one() {
        let room = 4.0 * 132.0;
        let places = |active| arrange(&[200.0; 13], active, room).iter().map(|&(index, _)| index).collect::<Vec<_>>();
        assert_eq!(places(0), [0, 1, 2]);
        assert_eq!(places(2), [0, 1, 2]);
        assert_eq!(places(9), [0, 1, 9]);
        // Those in the row are next to each other, also when a shorter one further on would fit.
        assert_eq!(arrange(&[128.0, 128.0, 128.0, 128.0, 60.0], 0, room), [(0, 128.0), (1, 128.0), (2, 128.0)]);
    }
}
