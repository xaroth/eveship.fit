use anyhow::Error;
use gpui::{
    ClipboardItem, Context, Entity, IntoElement, Render, SharedString, Subscription, Window, div, prelude::*, rgb,
};
use gpui_base::input::{InputEvent, Textarea, TextareaState};

use crate::{
    layout::Shared,
    theme,
    ui::{action, dialog, overlays::close, u},
};

/// The dialog that reads a fit from text.
pub struct Import {
    shared: Shared,
    text: Entity<TextareaState>,
    error: Option<SharedString>,
    _changes: Subscription,
}

impl Import {
    /// With what was pasted and what is wrong with it, or else with what is on the clipboard.
    pub fn open(shared: &Shared, failed: Option<(String, Error)>, window: &mut Window, cx: &mut gpui::App) {
        let (text, error) = match failed {
            Some((text, error)) => (text, Some(message(&error))),
            None => (cx.read_from_clipboard().as_ref().and_then(ClipboardItem::text).unwrap_or_default(), None),
        };
        let dialog = cx.new(|cx| Self::new(shared.clone(), text, error, window, cx));
        shared.overlays.update(cx, |overlays, cx| overlays.open_dialog(dialog.into(), cx));
    }

    fn new(
        shared: Shared,
        text: String,
        error: Option<SharedString>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let text = cx.new(|cx| {
            let mut area = TextareaState::new(window, cx)
                .rows(12)
                .placeholder("[Rifter, My Rifter]\nDamage Control II\n…")
                .default_value(text);
            area.set_editor_style(dialog::editor_style());
            area
        });
        text.update(cx, |text, cx| text.focus(window, cx));
        let changes = cx.subscribe(&text, |this, _, event, cx| {
            if matches!(event, InputEvent::Change) {
                this.error = None;
                cx.notify();
            }
        });
        Self { shared, text, error, _changes: changes }
    }

    fn import(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let text = self.text.read(cx).value();
        match self.shared.session.update(cx, |session, cx| session.import(&text, cx)) {
            Ok(()) => close(&self.shared.overlays, window, cx),
            Err(error) => {
                self.error = Some(message(&error));
                cx.notify();
            }
        }
    }
}

fn message(error: &Error) -> SharedString {
    format!("Could not import: {error:#}").into()
}

impl Render for Import {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let overlays = self.shared.overlays.clone();
        let filled = !self.text.read(cx).value().trim().is_empty();
        let cancel = action("cancel", "Cancel", true).on_click(move |_, window, cx| close(&overlays, window, cx));
        let import = action("import", "Import", filled)
            .when(filled, |button| button.on_click(cx.listener(|this, _, window, cx| this.import(window, cx))));
        dialog::frame(
            "Import Fit",
            div()
                .w(u(440.0))
                .child("Paste a fit in EFT, DNA or esf/1 format, or an ESI fitting or killmail.")
                .child(dialog::field(Textarea::new(&self.text)))
                .children(self.error.clone().map(|error| div().text_color(rgb(theme::BAD)).child(error)))
                .child(dialog::buttons([cancel.into_any_element(), import.into_any_element()])),
        )
    }
}
