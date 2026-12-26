use std::rc::Rc;

use gpui::{
    Anchor, AnyView, App, Context, Entity, FocusHandle, IntoElement, KeyDownEvent, Pixels, Point, SharedString, Window,
    anchored, deferred, div, prelude::*, rgb,
};

use super::{icon, u};
use crate::{
    root::{FocusNext, FocusPrevious},
    textures::{Paint, Source},
    theme,
};

pub type Run = Rc<dyn Fn(&mut Window, &mut App)>;

/// A line of a menu.
pub enum Entry {
    Item {
        label: SharedString,
        icon: Option<Source>,
        run: Run,
    },
    /// One that cannot be picked now.
    Disabled(SharedString),
    Separator,
}

impl Entry {
    pub fn new(label: impl Into<SharedString>, run: impl Fn(&mut Window, &mut App) + 'static) -> Self {
        Self::Item { label: label.into(), icon: None, run: Rc::new(run) }
    }

    pub fn disabled(label: impl Into<SharedString>) -> Self {
        Self::Disabled(label.into())
    }

    pub fn icon(self, name: &'static str) -> Self {
        self.source(Source::Ui(name))
    }

    pub fn source(mut self, source: Source) -> Self {
        if let Self::Item { icon, .. } = &mut self {
            *icon = Some(source);
        }
        self
    }
}

struct Menu {
    at: Point<Pixels>,
    /// The corner of it that is there.
    anchor: Anchor,
    entries: Vec<Entry>,
    /// The entry the pointer or the keys are on.
    active: Option<usize>,
}

/// What is shown above a layout: a menu or a dialog.
pub struct Overlays {
    menu: Option<Menu>,
    dialog: Option<AnyView>,
    /// A menu that draws itself, with its top right corner at a point.
    popup: Option<(Point<Pixels>, AnyView)>,
    /// Gets the focus back.
    home: FocusHandle,
    /// Of the menu, popup or dialog that is open.
    menu_focus: FocusHandle,
    popup_focus: FocusHandle,
    dialog_focus: FocusHandle,
    /// Had the focus before a menu or popup took it.
    before: Option<FocusHandle>,
    /// What was opened has yet to take the focus.
    taking: bool,
}

impl Overlays {
    pub fn new(home: FocusHandle, cx: &mut App) -> Self {
        let (menu_focus, popup_focus, dialog_focus) = (cx.focus_handle(), cx.focus_handle(), cx.focus_handle());
        let (menu, dialog, popup, before) = (None, None, None, None);
        Self { menu, dialog, popup, home, menu_focus, popup_focus, dialog_focus, before, taking: false }
    }

    pub fn open_menu(&mut self, at: Point<Pixels>, entries: Vec<Entry>, cx: &mut Context<Self>) {
        self.open_menu_from(Anchor::TopLeft, at, entries, cx);
    }

    /// With its top right corner at a point.
    pub fn open_menu_left_of(&mut self, at: Point<Pixels>, entries: Vec<Entry>, cx: &mut Context<Self>) {
        self.open_menu_from(Anchor::TopRight, at, entries, cx);
    }

    fn open_menu_from(&mut self, anchor: Anchor, at: Point<Pixels>, entries: Vec<Entry>, cx: &mut Context<Self>) {
        self.menu = Some(Menu { at, anchor, entries, active: None });
        self.taking = true;
        cx.notify();
    }

    pub fn open_dialog(&mut self, dialog: AnyView, cx: &mut Context<Self>) {
        self.menu = None;
        self.popup = None;
        self.dialog = Some(dialog);
        self.before = None;
        self.taking = true;
        cx.notify();
    }

    pub fn open_popup(&mut self, at: Point<Pixels>, popup: AnyView, cx: &mut Context<Self>) {
        self.menu = None;
        self.popup = Some((at, popup));
        self.taking = true;
        cx.notify();
    }

    pub fn has_popup(&self) -> bool {
        self.popup.is_some()
    }

    pub fn is_open(&self) -> bool {
        self.menu.is_some() || self.popup.is_some() || self.dialog.is_some()
    }

    pub fn has_dialog(&self) -> bool {
        self.dialog.is_some()
    }

    /// What the keys stay within while a dialog is open.
    pub fn dialog_focus(&self) -> Option<FocusHandle> {
        self.dialog.as_ref().map(|_| self.dialog_focus.clone())
    }

    pub fn close(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.menu = None;
        self.popup = None;
        let before = self.before.take();
        if self.dialog.take().is_some() {
            window.focus(&self.home, cx);
        } else if let Some(before) = before {
            window.focus(&before, cx);
        }
        cx.notify();
    }

    fn take_focus(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !std::mem::take(&mut self.taking) {
            return;
        }
        if self.dialog.is_some() {
            // Unless something in it, like a text field, has it already; known once it is drawn.
            let focus = self.dialog_focus.clone();
            cx.defer_in(window, move |_, window, cx| {
                if !focus.contains_focused(window, cx) {
                    window.focus(&focus, cx);
                }
            });
            return;
        }
        let focus = if self.menu.is_some() { &self.menu_focus } else { &self.popup_focus };
        self.before = window.focused(cx).or(self.before.take());
        window.focus(focus, cx);
    }

    /// As the website walks a menu; Tab does nothing in one.
    fn menu_key(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let Some(menu) = &mut self.menu else { return };
        let items = menu.entries.iter().enumerate().filter(|(_, entry)| matches!(entry, Entry::Item { .. }));
        let items: Vec<usize> = items.map(|(index, _)| index).collect();
        let at = menu.active.and_then(|active| items.iter().position(|&index| index == active));
        let count = items.len();
        let next = match event.keystroke.key.as_str() {
            "down" => at.map_or(0, |at| (at + 1) % count.max(1)),
            "up" => at.and_then(|at| at.checked_sub(1)).unwrap_or(count.saturating_sub(1)),
            "home" => 0,
            "end" => count.saturating_sub(1),
            "enter" | "space" => {
                let Some(Entry::Item { run, .. }) = menu.active.and_then(|active| menu.entries.get(active)) else {
                    return;
                };
                let run = run.clone();
                cx.stop_propagation();
                self.close(window, cx);
                window.defer(cx, move |window, cx| run(window, cx));
                return;
            }
            _ => return,
        };
        cx.stop_propagation();
        menu.active = items.get(next).copied();
        cx.notify();
    }
}

/// Closes what is open; for an entity that is being updated itself.
pub fn close(overlays: &Entity<Overlays>, window: &mut Window, cx: &mut App) {
    overlays.update(cx, |overlays, cx| overlays.close(window, cx));
}

impl Render for Overlays {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.take_focus(window, cx);
        let this = cx.entity();
        let menu = self.menu.as_ref().map(|menu| {
            let entries = menu.entries.iter().enumerate().map(|(index, entry)| {
                let (label, source, run) = match entry {
                    Entry::Item { label, icon, run } => (label, *icon, run),
                    Entry::Disabled(label) => {
                        let item = div().py(u(4.0)).pl(u(30.0)).pr(u(16.0)).whitespace_nowrap();
                        return item.text_color(rgb(theme::MUTED)).opacity(0.6).child(label.clone()).into_any_element();
                    }
                    Entry::Separator => {
                        return div().h(u(1.0)).my(u(4.0)).bg(rgb(theme::BORDER)).into_any_element();
                    }
                };
                let item = div()
                    .id(("menu-item", index))
                    .flex()
                    .items_center()
                    .gap(u(6.0))
                    .py(u(4.0))
                    .pl(u(8.0))
                    .pr(u(16.0))
                    .whitespace_nowrap()
                    .child(
                        div().flex_none().size(u(16.0)).children(source.map(|source| icon(source, 16.0, Paint::Plain))),
                    )
                    .child(div().max_w(u(320.0)).truncate().child(label.clone()));
                let (this, run) = (this.clone(), run.clone());
                item.when(menu.active == Some(index), |item| item.bg(rgb(theme::MENU_HOVER)))
                    .on_hover(cx.listener(move |this, over: &bool, _, cx| {
                        if let Some(menu) = this.menu.as_mut().filter(|_| *over) {
                            menu.active = Some(index);
                            cx.notify();
                        }
                    }))
                    .on_click(move |_, window, cx| {
                        close(&this, window, cx);
                        run(window, cx);
                    })
                    .into_any_element()
            });
            let list = div()
                .id("menu")
                .track_focus(&self.menu_focus)
                .on_key_down(cx.listener(Self::menu_key))
                .on_action(|_: &FocusNext, _, _| {})
                .on_action(|_: &FocusPrevious, _, _| {})
                .occlude()
                .min_w(u(160.0))
                .max_h(window.viewport_size().height)
                .overflow_y_scroll()
                .py(u(6.0))
                .border_1()
                .border_color(rgb(theme::INPUT_BORDER))
                .bg(rgb(theme::MENU))
                .on_mouse_down_out(cx.listener(|this, _, window, cx| this.close(window, cx)))
                .children(entries);
            deferred(anchored().anchor(menu.anchor).position(menu.at).snap_to_window().child(list)).with_priority(3)
        });
        let popup = self.popup.clone().map(|(at, popup)| {
            let popup = div()
                .id("popup")
                .track_focus(&self.popup_focus)
                .occlude()
                .on_mouse_down_out(cx.listener(|this, _, window, cx| this.close(window, cx)))
                .child(popup);
            deferred(anchored().anchor(Anchor::TopRight).position(at).snap_to_window().child(popup)).with_priority(3)
        });
        let dialog = self.dialog.clone().map(|dialog| {
            let shade = div()
                .id("dialog")
                .track_focus(&self.dialog_focus)
                .occlude()
                .absolute()
                .inset_0()
                .flex()
                .items_center()
                .justify_center()
                .bg(theme::alpha(0, 0.6))
                .child(dialog);
            deferred(shade).with_priority(2)
        });
        div().absolute().inset_0().children(menu).children(popup).children(dialog)
    }
}
