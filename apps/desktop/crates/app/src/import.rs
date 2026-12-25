use anyhow::{Error, Result};
use fitting::ImportError;
use gpui::{
    App, AppContext as _, ClipboardItem, Context, Entity, IntoElement, Render, SharedString, Subscription, Task,
    Window, div, prelude::*, rgb,
};
use gpui_base::input::{InputEvent, Textarea, TextareaState};

use crate::{
    layout::Shared,
    theme,
    ui::{action, dialog, overlays::close, u},
};

/// Opens the fit in `text`, which for a killmail link first has to come from ESI.
pub fn open_fit(shared: &Shared, text: &str, cx: &mut App) -> Task<Result<()>> {
    let session = shared.session.clone();
    let opened = session.update(cx, |session, cx| session.import(text, cx));
    let link = opened.as_ref().err().and_then(|error| match error.downcast_ref() {
        Some(ImportError::Killmail(link)) => Some(link.clone()),
        _ => None,
    });
    let Some(link) = link else { return Task::ready(opened) };
    let clients = shared.clients.clone();
    let asked = cx.background_spawn(async move { clients.killmail(&link) });
    // As the website, this replaces whatever is open by then.
    cx.spawn(async move |cx| {
        let killmail = asked.await?;
        session.update(cx, |session, cx| session.import(&killmail, cx))
    })
}

/// The dialog that reads a fit from text.
pub struct Import {
    shared: Shared,
    text: Entity<TextareaState>,
    error: Option<SharedString>,
    /// Dropped with the dialog, so that cancelling it opens nothing.
    opening: Option<Task<()>>,
    _changes: Subscription,
}

impl Import {
    /// With what was pasted and what is wrong with it, or else with what is on the clipboard.
    pub fn open(shared: &Shared, failed: Option<(String, Error)>, window: &mut Window, cx: &mut App) {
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
                this.opening = None;
                cx.notify();
            }
        });
        Self { shared, text, error, opening: None, _changes: changes }
    }

    fn import(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let text = self.text.read(cx).value();
        let opened = open_fit(&self.shared, &text, cx);
        self.opening = Some(cx.spawn_in(window, async move |this, cx| {
            let opened = opened.await;
            // Only fails when the dialog is closed.
            let _ = this.update_in(cx, |this, window, cx| {
                this.opening = None;
                match opened {
                    Ok(()) => close(&this.shared.overlays, window, cx),
                    Err(error) => this.error = Some(message(&error)),
                }
                cx.notify();
            });
        }));
        cx.notify();
    }
}

fn message(error: &Error) -> SharedString {
    format!("Could not import: {error:#}").into()
}

impl Render for Import {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let overlays = self.shared.overlays.clone();
        let filled = !self.text.read(cx).value().trim().is_empty() && self.opening.is_none();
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
