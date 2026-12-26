use std::path::PathBuf;
use std::sync::Arc;

use gpui::{
    AnyView, App, ClipboardItem, Context, FocusHandle, KeyBinding, Window, actions, div, prelude::*, px, relative, rgb,
};

use crate::{
    clients::Clients,
    damage_profiles::DamageProfiles,
    data::{self, Loading},
    import::{self, Import},
    layout::{Layout, Shared},
    prices::Prices,
    saved::Saved,
    session::Session,
    textures, theme,
    ui::{Overlays, overlays::close, u},
};

/// How large the content is in EVE's pixels; the window scales it to fit.
pub const SIZE: (f32, f32) = (1380.0, 694.0);
const SCALES: (f32, f32) = (0.6, 3.0);

actions!(
    eveship_fit,
    [
        Paste,
        /// Closes what is on top, or stops renaming.
        Close,
        /// Moves the keys to the next thing they reach, or the one before.
        FocusNext,
        FocusPrevious
    ]
);

pub fn init(cx: &mut App) {
    gpui_base::init(cx);
    let paste = if cfg!(target_os = "macos") { "cmd-v" } else { "ctrl-v" };
    // Of a context, as one without goes before those of a text field.
    cx.bind_keys([
        KeyBinding::new(paste, Paste, Some("Root")),
        KeyBinding::new("escape", Close, Some("Root")),
        KeyBinding::new("tab", FocusNext, Some("Root")),
        KeyBinding::new("shift-tab", FocusPrevious, Some("Root")),
    ]);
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
    layout: AnyView,
    focus: FocusHandle,
    /// Pixels of the screen for each of EVE's, which the icons are made for.
    icon_scale: f32,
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
        let layout = layout.build(shared.clone(), window, cx);
        Self { shared, layout, focus, icon_scale: 0.0 }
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

    fn scale(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let viewport = window.viewport_size();
        let scale = (f32::from(viewport.width) / SIZE.0).min(f32::from(viewport.height) / SIZE.1);
        let scale = scale.clamp(SCALES.0, SCALES.1);
        window.set_rem_size(px(scale));
        let icon_scale = scale * window.scale_factor();
        if icon_scale != self.icon_scale {
            self.icon_scale = icon_scale;
            if let Some(textures) = cx.default_global::<textures::Current>().0.clone() {
                textures.forget_icons(cx);
            }
        }
    }

    #[cfg(test)]
    pub fn parts(&self) -> (&Shared, &AnyView) {
        (&self.shared, &self.layout)
    }
}

impl Render for Root {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.scale(window, cx);
        div()
            .track_focus(&self.focus)
            .key_context("Root")
            .on_action(cx.listener(|this, _: &Paste, window, cx| this.paste(window, cx)))
            .on_action(cx.listener(|this, _: &Close, window, cx| close(&this.shared.overlays, window, cx)))
            .on_action(cx.listener(|this, _: &FocusNext, window, cx| this.walk(false, window, cx)))
            .on_action(cx.listener(|this, _: &FocusPrevious, window, cx| this.walk(true, window, cx)))
            .relative()
            .size_full()
            .flex()
            .items_center()
            .justify_center()
            .bg(rgb(theme::BACKGROUND))
            .text_color(rgb(theme::TEXT))
            .font_family("Noto Sans")
            .text_size(u(13.0))
            // That of the font itself, as on the website.
            .line_height(relative(1.362))
            .child(self.layout.clone())
            .child(self.shared.overlays.clone())
    }
}
