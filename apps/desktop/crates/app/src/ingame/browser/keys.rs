//! The keys that walk the list, as the website's tree does.

use gpui::{Context, KeyDownEvent, Window, point, px};
use gpui_base::input::MoveDown;

use super::{
    Browser, Listing, fits_of,
    tree::{self, Kind, Leaves, Opened, Row},
};

/// The row the keys are on, while the list has the focus.
#[derive(Clone, Copy)]
pub struct Cursor {
    pub index: usize,
    /// Only marked for the keys, not after a click.
    pub marked: bool,
}

/// What a key does to the row it is on.
enum Press {
    Move(usize),
    Toggle(Opened),
    Open(i32, usize),
    Fit(i32),
    Search,
}

impl Browser {
    /// Goes from the search into the list.
    pub(super) fn enter_tree(&mut self, _: &MoveDown, window: &mut Window, cx: &mut Context<Self>) {
        if self.nodes(cx).is_empty() {
            return;
        }
        cx.stop_propagation();
        window.focus(&self.tree_focus, cx);
        self.move_to(0, window, cx);
    }

    pub(super) fn key(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let Some(cursor) = self.cursor else { return };
        let Some(press) = self.press(cursor.index, event, cx) else { return };
        cx.stop_propagation();
        self.cursor = Some(Cursor { marked: true, ..cursor });
        match press {
            Press::Move(index) => self.move_to(index, window, cx),
            Press::Toggle(opened) => {
                let open = &mut self.page_mut().open;
                if !open.remove(&opened) {
                    open.insert(opened);
                }
            }
            Press::Open(hull, index) => {
                let text = self.query(cx).text;
                self.shared.session.update(cx, |session, cx| {
                    if let Some(fit) = fits_of(session, hull, &text).get(index).map(|&fit| fit.clone()) {
                        session.open(fit, cx);
                    }
                });
            }
            Press::Fit(type_id) => {
                self.shared.session.update(cx, |session, cx| session.fit_type(type_id, None, cx));
            }
            Press::Search => self.page().search.update(cx, |search, cx| search.focus(window, cx)),
        }
        cx.notify();
    }

    fn press(&mut self, index: usize, event: &KeyDownEvent, cx: &Context<Self>) -> Option<Press> {
        let nodes = self.nodes(cx);
        let text = self.query(cx).text;
        let session = self.shared.session.read(cx);
        let count = |hull: i32| fits_of(session, hull, &text).len();
        let leaves = if self.listing == Listing::Hulls { Leaves::Hulls(&count) } else { Leaves::Types };
        let rows = tree::rows(&nodes, &self.page().open, &leaves);
        let row = rows.get(index)?;
        let opened = match row.kind {
            Kind::Branch(branch) => Some(Opened::Branch(branch.key)),
            Kind::Hull(hull, _) => Some(Opened::Hull(hull)),
            _ => None,
        };
        let key = event.keystroke.key.as_str();
        if matches!(key, "enter" | "space") {
            return match row.kind {
                Kind::Fit(hull, index) => Some(Press::Open(hull, index)),
                Kind::Type(type_id) => Some(Press::Fit(type_id)),
                _ => opened.map(Press::Toggle),
            };
        }
        let held = event.keystroke.modifiers;
        if held.alt || held.control || held.platform || held.shift {
            return None;
        }
        let next = |index: usize| (index < rows.len()).then_some(Press::Move(index));
        match key {
            "down" => next(index + 1),
            "up" => index.checked_sub(1).map_or(Some(Press::Search), next),
            "home" => next(0),
            "end" => next(rows.len() - 1),
            "right" if row.open => next(index + 1),
            "right" => opened.map(Press::Toggle),
            "left" if row.open => opened.map(Press::Toggle),
            "left" => parent(&rows, index).map(Press::Move),
            _ => None,
        }
    }

    /// Moves to a row, and scrolls to it as a browser does on focus.
    fn move_to(&mut self, index: usize, window: &Window, cx: &mut Context<Self>) {
        self.cursor = Some(Cursor { index, marked: true });
        let nodes = self.nodes(cx);
        let text = self.query(cx).text;
        let session = self.shared.session.read(cx);
        let count = |hull: i32| fits_of(session, hull, &text).len();
        let leaves = if self.listing == Listing::Hulls { Leaves::Hulls(&count) } else { Leaves::Types };
        let page = self.page();
        let rows = tree::rows(&nodes, &page.open, &leaves);
        let unit = f32::from(window.rem_size());
        let shown = f32::from(page.scroll.bounds().size.height) / unit;
        let top = -f32::from(page.scroll.offset().y) / unit;
        let to = scrolled(&rows, index, top, shown);
        if to != top {
            page.scroll.set_offset(point(px(0.0), px(-to * unit)));
        }
        cx.notify();
    }
}

fn parent(rows: &[Row], index: usize) -> Option<usize> {
    rows[..index].iter().rposition(|row| row.depth < rows[index].depth)
}

/// Where to scroll to for a row: not at all when it is in view, to the near edge when a part is, else to the middle.
fn scrolled(rows: &[Row], index: usize, top: f32, shown: f32) -> f32 {
    let start: f32 = rows[..index].iter().map(|row| row.height).sum();
    let height = rows[index].height;
    let (end, bottom) = (start + height, top + shown);
    let to = if start >= top && end <= bottom {
        return top;
    } else if end <= top || start >= bottom {
        start - (shown - height) / 2.0
    } else if start < top {
        start
    } else {
        end - shown
    };
    let total: f32 = rows.iter().map(|row| row.height).sum();
    to.min(total - shown).max(0.0)
}
