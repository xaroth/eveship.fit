use std::path::PathBuf;
use std::rc::Rc;
use std::sync::Arc;

use gpui::{
    Action, AnyView, App, ClipboardItem, Context, Entity, FocusHandle, KeyBinding, KeyBindingContextPredicate, Window,
    actions, div, prelude::*, relative, rgb,
};

use crate::{
    clients::Clients,
    damage_profiles::DamageProfiles,
    data::{self, Loading},
    import::{self, Import},
    layout::{Layout, Shared},
    prices::Prices,
    saved::Saved,
    session::{Session, Switched},
    tabs::{Tabs, row},
    theme,
    ui::{Overlays, overlays::close, u},
};

/// Of the first window, which fits all of a layout at the size of EVE's pixels.
pub const SIZE: (f32, f32) = (1380.0, 694.0 + row::HEIGHT);

actions!(
    eveship_fit,
    [
        Paste,
        /// Closes what is on top, or stops renaming.
        Close,
        /// Moves the keys to the next thing they reach, or the one before.
        FocusNext,
        FocusPrevious,
        NewTab,
        CloseTab,
        /// Opens the last closed one.
        ReopenTab,
        NextTab,
        PreviousTab,
        ShowLastTab
    ]
);

/// By its place, from 0.
#[derive(Clone, Debug, PartialEq, Action)]
#[action(namespace = eveship_fit, no_json)]
struct ShowTab(usize);

pub fn init(cx: &mut App) {
    gpui_base::init(cx);
    let paste = if cfg!(target_os = "macos") { "cmd-v" } else { "ctrl-v" };
    // Of a context, as one without goes before those of a text field.
    cx.bind_keys([
        KeyBinding::new(paste, Paste, Some("Root")),
        KeyBinding::new("escape", Close, Some("Root")),
        KeyBinding::new("tab", FocusNext, Some("Root")),
        KeyBinding::new("shift-tab", FocusPrevious, Some("Root")),
        KeyBinding::new("ctrl-tab", NextTab, Some("Root")),
        KeyBinding::new("ctrl-shift-tab", PreviousTab, Some("Root")),
    ]);
    let mut tab_keys: Vec<(String, Box<dyn Action>)> = vec![
        ("t".into(), Box::new(NewTab)),
        ("w".into(), Box::new(CloseTab)),
        ("f4".into(), Box::new(CloseTab)),
        ("shift-t".into(), Box::new(ReopenTab)),
        ("9".into(), Box::new(ShowLastTab)),
    ];
    tab_keys.extend((0..8).map(|place| ((place + 1).to_string(), Box::new(ShowTab(place)) as Box<dyn Action>)));
    let root = Rc::new(KeyBindingContextPredicate::parse("Root").expect("a name"));
    let tab_keys: Vec<_> = tab_keys
        .into_iter()
        .map(|(key, action)| {
            // With Cmd on macOS, and Ctrl elsewhere.
            KeyBinding::load(&format!("secondary-{key}"), action, Some(root.clone()), false, None, cx).expect("a key")
        })
        .collect();
    cx.bind_keys(tab_keys);
    let fonts = [
        include_bytes!("../fonts/NotoSans-Regular.ttf").as_slice(),
        include_bytes!("../fonts/NotoSans-SemiBold.ttf").as_slice(),
    ];
    if let Err(error) = cx.text_system().add_fonts(fonts.map(Into::into).into()) {
        eprintln!("Cannot use the font of the website: {error:#}");
    }
}

/// Where to keep things on this computer.
pub struct Dirs {
    /// EVE's data, which can be downloaded again.
    pub cache: PathBuf,
    /// The saved fits.
    pub data: PathBuf,
}

/// The content of the window: a layout, with what is open above it.
pub struct Root {
    shared: Shared,
    tabs: Entity<row::Row>,
    layout: AnyView,
    focus: FocusHandle,
}

impl Root {
    pub fn new(
        dirs: Dirs,
        clients: Arc<dyn Clients>,
        layout: Layout,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let focus = cx.focus_handle();
        focus.focus(window, cx);
        // What had it can go away, and then no key would arrive.
        cx.on_focus_lost(window, |this, window, cx| window.focus(&this.focus, cx)).detach();
        let session = cx.new(|_| Session::new(Saved::open(&dirs.data), DamageProfiles::open(&dirs.data)));
        let loading = cx.new(|_| Loading::default());
        data::follow(dirs.cache, &session, &loading, cx);
        let overlays = cx.new(|cx| Overlays::new(focus.clone(), cx));
        let prices = cx.new(|cx| Prices::new(session.clone(), clients.clone(), cx));
        let shared = Shared { session, loading, overlays, prices, clients };
        cx.subscribe_in(&shared.session, window, |this, _, Switched, window, cx| {
            // What is carried and what is in a menu are of the fit before.
            cx.stop_active_drag(window);
            let overlays = this.shared.overlays.read(cx);
            if overlays.is_open() && !overlays.has_dialog() {
                close(&this.shared.overlays, window, cx);
            }
        })
        .detach();
        let tabs = cx.new(|cx| row::Row::new(shared.clone(), cx));
        let layout = layout.build(shared.clone(), window, cx);
        Self { shared, tabs, layout, focus }
    }

    /// By a key, which a dialog that is open keeps.
    fn change_tabs(&self, change: impl FnOnce(&mut Tabs), cx: &mut Context<Self>) {
        if !self.shared.overlays.read(cx).has_dialog() {
            self.shared.session.update(cx, |session, cx| session.change_tabs(change, cx));
        }
    }

    fn paste(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let text = cx.read_from_clipboard().as_ref().and_then(ClipboardItem::text).unwrap_or_default();
        if text.trim().is_empty() || self.shared.overlays.read(cx).has_dialog() {
            return;
        }
        match self.shared.session.update(cx, |session, cx| session.paste_mutation(&text, cx)) {
            Some(true) => return,
            Some(false) => {
                let error = anyhow::anyhow!("This module does not fit on the ship");
                return Import::open(&self.shared, Some((text, error)), window, cx);
            }
            None => {}
        }
        let opened = import::open_fit(&self.shared, &text, cx);
        let shared = self.shared.clone();
        cx.spawn_in(window, async move |_, cx| {
            if let Err(error) = opened.await {
                // Only fails when the window is closed.
                let _ = cx.update(|window, cx| Import::open(&shared, Some((text, error)), window, cx));
            }
        })
        .detach();
    }

    fn walk(&mut self, back: bool, window: &mut Window, cx: &mut Context<Self>) {
        let dialog = self.shared.overlays.read(cx).dialog_focus();
        // A dialog keeps the keys within it.
        for _ in 0..500 {
            if back {
                window.focus_prev(cx);
            } else {
                window.focus_next(cx);
            }
            if dialog.as_ref().is_none_or(|dialog| dialog.contains_focused(window, cx)) {
                break;
            }
        }
    }

    #[cfg(test)]
    pub fn tabs(&self) -> &Entity<row::Row> {
        &self.tabs
    }

    #[cfg(test)]
    pub fn parts(&self) -> (&Shared, &AnyView) {
        (&self.shared, &self.layout)
    }
}

impl Render for Root {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .track_focus(&self.focus)
            .key_context("Root")
            .on_action(cx.listener(|this, _: &Paste, window, cx| this.paste(window, cx)))
            .on_action(cx.listener(|this, _: &Close, window, cx| close(&this.shared.overlays, window, cx)))
            .on_action(cx.listener(|this, _: &FocusNext, window, cx| this.walk(false, window, cx)))
            .on_action(cx.listener(|this, _: &FocusPrevious, window, cx| this.walk(true, window, cx)))
            .on_action(cx.listener(|this, _: &NewTab, _, cx| this.change_tabs(Tabs::add, cx)))
            .on_action(cx.listener(|this, _: &CloseTab, _, cx| {
                this.change_tabs(|tabs| tabs.close(tabs.active().id), cx);
            }))
            .on_action(cx.listener(|this, _: &ReopenTab, _, cx| this.change_tabs(Tabs::reopen, cx)))
            .on_action(cx.listener(|this, _: &NextTab, _, cx| this.change_tabs(|tabs| tabs.step(false), cx)))
            .on_action(cx.listener(|this, _: &PreviousTab, _, cx| this.change_tabs(|tabs| tabs.step(true), cx)))
            .on_action(cx.listener(|this, show: &ShowTab, _, cx| this.change_tabs(|tabs| tabs.show_at(show.0), cx)))
            .on_action(cx.listener(|this, _: &ShowLastTab, _, cx| this.change_tabs(Tabs::show_last, cx)))
            .relative()
            .size_full()
            // The layout first, as it says how large the panels are drawn, and with them the tabs.
            .flex()
            .flex_col_reverse()
            .bg(rgb(theme::BACKGROUND))
            .text_color(rgb(theme::TEXT))
            .font_family("Noto Sans")
            .text_size(u(13.0))
            // That of the font itself, as on the website.
            .line_height(relative(1.362))
            .child(div().flex_1().min_h_0().w_full().child(self.layout.clone()))
            .child(self.tabs.clone())
            .child(self.shared.overlays.clone())
    }
}
