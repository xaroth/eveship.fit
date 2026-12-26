//! Saving, copying and sharing a fit.

use std::rc::Rc;

use fitting::{Fit, Game, is_same};
use gpui::{App, AppContext as _, ClipboardItem, SharedString, Window};

use crate::{
    layout::Shared,
    ui::{
        Entry,
        dialog::{Confirm, Name},
        overlays::Run,
    },
};

/// Saves the open fit; asks for a name when it has none.
pub fn save_current(shared: &Shared, window: &mut Window, cx: &mut App) {
    let Some(fit) = shared.session.read(cx).simulation().map(|simulation| simulation.fit().clone()) else { return };
    if fit.name.as_deref().is_some_and(|name| !name.trim().is_empty()) {
        save(shared, fit, cx);
        return;
    }
    let (to, tab) = (shared.clone(), shared.session.read(cx).tabs().active().id);
    let submit = move |name: SharedString, _: &mut Window, cx: &mut App| {
        to.session.update(cx, |session, cx| {
            // A killmail that arrived late can have opened another.
            session.change_tabs(|tabs| tabs.show(tab), cx);
            session.edit(|current| Some(current.with_name(&name)), cx);
        });
        let fit = to.session.read(cx).simulation().map(|simulation| simulation.fit().clone());
        if let Some(fit) = fit {
            save(&to, fit, cx);
        }
    };
    let overlays = shared.overlays.clone();
    let dialog = cx.new(|cx| Name::new(overlays, ("Save Fit", "Name this fit."), submit, window, cx));
    shared.overlays.update(cx, |overlays, cx| overlays.open_dialog(dialog.into(), cx));
}

fn save(shared: &Shared, fit: Fit, cx: &mut App) {
    let other = shared.session.read(cx).saved().same_name(&fit).is_some_and(|saved| !is_same(saved, &fit));
    if !other {
        store(shared, fit, cx);
        return;
    }
    let name = fit.name.as_deref().unwrap_or_default();
    let text = format!("A fit named \"{name}\" is already saved for this hull. Overwrite it?");
    let to = shared.clone();
    let overwrite = move |_: &mut Window, cx: &mut App| store(&to, fit.clone(), cx);
    confirm(shared, "Overwrite Fit?", text, Some(("Overwrite", Rc::new(overwrite))), cx);
}

fn store(shared: &Shared, fit: Fit, cx: &mut App) {
    if let Err(error) = shared.session.update(cx, |session, cx| session.save(fit, cx)) {
        confirm(shared, "Save Fit", format!("Could not save this fit: {error:#}"), None, cx);
    }
}

pub fn delete(shared: &Shared, fit: Fit, cx: &mut App) {
    let text = format!("Delete the fit \"{}\"?", fit.name.as_deref().unwrap_or("Unnamed"));
    let to = shared.clone();
    let delete = move |_: &mut Window, cx: &mut App| {
        if let Err(error) = to.session.update(cx, |session, cx| session.remove_saved(&fit, cx)) {
            confirm(&to, "Delete Fitting", format!("Could not delete this fit: {error:#}"), None, cx);
        }
    };
    confirm(shared, "Delete Fitting?", text, Some(("Delete", Rc::new(delete))), cx);
}

fn confirm(shared: &Shared, title: &'static str, text: String, action: Option<(&'static str, Run)>, cx: &mut App) {
    let dialog = cx.new(|_| Confirm {
        overlays: shared.overlays.clone(),
        title: title.into(),
        text: text.into(),
        action: action.map(|(label, run)| (label.into(), run)),
    });
    shared.overlays.update(cx, |overlays, cx| overlays.open_dialog(dialog.into(), cx));
}

/// For a menu: a fit as text.
pub fn copy_entries(shared: &Shared, fit: &Fit) -> [Entry; 2] {
    let entry = |label: &'static str, write: fn(&Game, &Fit) -> Option<String>| {
        let (shared, fit) = (shared.clone(), fit.clone());
        Entry::new(label, move |_, cx| {
            copy(&shared, |game| write(game, &fit), cx);
        })
    };
    [entry("Copy as EFT", Game::to_eft), entry("Copy as esf/1", Game::to_esf)]
}

/// Puts text on the clipboard; whether there was any.
pub fn copy(shared: &Shared, text: impl FnOnce(&Game) -> Option<String>, cx: &mut App) -> bool {
    let text = shared.session.read(cx).game().and_then(|game| text(game));
    let copied = text.is_some();
    if let Some(text) = text {
        cx.write_to_clipboard(ClipboardItem::new_string(text));
    }
    copied
}
