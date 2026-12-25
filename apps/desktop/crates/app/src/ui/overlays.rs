use std::rc::Rc;

use gpui::{
    Anchor, AnyView, App, Context, Entity, FocusHandle, IntoElement, Pixels, Point, SharedString, Window, anchored,
    deferred, div, prelude::*, rgb,
};

use super::{texture, u};
use crate::theme;

pub type Run = Rc<dyn Fn(&mut Window, &mut App)>;

/// A line of a menu.
pub enum Entry {
    Item {
        label: SharedString,
        icon: Option<&'static str>,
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

    pub fn icon(mut self, name: &'static str) -> Self {
        if let Self::Item { icon, .. } = &mut self {
            *icon = Some(name);
        }
        self
    }
}

struct Menu {
    at: Point<Pixels>,
    entries: Vec<Entry>,
}

/// What is shown above a layout: a menu or a dialog.
pub struct Overlays {
    menu: Option<Menu>,
    dialog: Option<AnyView>,
    /// A menu that draws itself, with its top right corner at a point.
    popup: Option<(Point<Pixels>, AnyView)>,
    /// Gets the focus back.
    home: FocusHandle,
}

impl Overlays {
    pub fn new(home: FocusHandle) -> Self {
        Self { menu: None, dialog: None, popup: None, home }
    }

    pub fn open_menu(&mut self, at: Point<Pixels>, entries: Vec<Entry>, cx: &mut Context<Self>) {
        self.menu = Some(Menu { at, entries });
        cx.notify();
    }

    pub fn open_dialog(&mut self, dialog: AnyView, cx: &mut Context<Self>) {
        self.menu = None;
        self.popup = None;
        self.dialog = Some(dialog);
        cx.notify();
    }

    pub fn open_popup(&mut self, at: Point<Pixels>, popup: AnyView, cx: &mut Context<Self>) {
        self.menu = None;
        self.popup = Some((at, popup));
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

    pub fn close(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.menu = None;
        self.popup = None;
        if self.dialog.take().is_some() {
            window.focus(&self.home, cx);
        }
        cx.notify();
    }
}

/// Closes what is open; for an entity that is being updated itself.
pub fn close(overlays: &Entity<Overlays>, window: &mut Window, cx: &mut App) {
    overlays.update(cx, |overlays, cx| overlays.close(window, cx));
}

impl Render for Overlays {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let this = cx.entity();
        let menu = self.menu.as_ref().map(|menu| {
            let entries = menu.entries.iter().enumerate().map(|(index, entry)| {
                let (label, icon, run) = match entry {
                    Entry::Item { label, icon, run } => (label, icon, run),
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
                    .child(div().flex_none().size(u(16.0)).children(icon.map(|icon| texture(icon, 16.0))))
                    .child(label.clone());
                let (this, run) = (this.clone(), run.clone());
                item.hover(|style| style.bg(rgb(theme::MENU_HOVER)))
                    .on_click(move |_, window, cx| {
                        close(&this, window, cx);
                        run(window, cx);
                    })
                    .into_any_element()
            });
            let list = div()
                .id("menu")
                .occlude()
                .min_w(u(160.0))
                .py(u(6.0))
                .border_1()
                .border_color(rgb(theme::INPUT_BORDER))
                .bg(rgb(theme::MENU))
                .on_mouse_down_out(cx.listener(|this, _, window, cx| this.close(window, cx)))
                .children(entries);
            deferred(anchored().anchor(Anchor::TopLeft).position(menu.at).snap_to_window().child(list)).with_priority(3)
        });
        let popup = self.popup.clone().map(|(at, popup)| {
            let popup = div()
                .id("popup")
                .occlude()
                .on_mouse_down_out(cx.listener(|this, _, window, cx| this.close(window, cx)))
                .child(popup);
            deferred(anchored().anchor(Anchor::TopRight).position(at).snap_to_window().child(popup)).with_priority(3)
        });
        let dialog = self.dialog.clone().map(|dialog| {
            let shade = div()
                .id("dialog")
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
