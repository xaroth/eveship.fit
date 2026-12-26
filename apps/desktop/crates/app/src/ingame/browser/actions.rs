use gpui::{ClickEvent, Context, IntoElement, div, prelude::*};

use super::Browser;
use crate::{
    import::Import,
    ingame::save,
    textures::{Paint, Source},
    ui::{action, frame, icon, texture, tip, u},
};

impl Browser {
    /// The buttons below the list: save, import, copy and open on the website.
    pub(super) fn actions(&self, cx: &Context<Self>) -> impl IntoElement + use<> {
        let session = self.shared.session.read(cx);
        let has_fit = session.simulation().is_some();
        let label = if session.is_just_saved() { "Saved" } else { "Save" };
        let save = action("save", label, has_fit).when(has_fit, |button| {
            button.on_click(cx.listener(|this, _, window, cx| save::save_current(&this.shared, window, cx)))
        });
        let can_import = session.data().is_some();
        let import = action("import", "Import…", can_import).when(can_import, |button| {
            button.on_click(cx.listener(|this, _, window, cx| Import::open(&this.shared, None, window, cx)))
        });
        let image =
            div().when(!has_fit, |image| image.opacity(0.5)).child(texture("eveicon/system_icons/export_16px", 16.0));
        let copy = frame("copy", has_fit).w(u(32.0)).child(image).when(has_fit, |button| {
            button.on_click(cx.listener(|this, event: &ClickEvent, _, cx| {
                let session = this.shared.session.read(cx);
                let Some(fit) = session.simulation().map(|simulation| simulation.fit().clone()) else { return };
                let entries = save::copy_entries(&this.shared, &fit).into();
                this.shared.overlays.update(cx, |overlays, cx| overlays.open_menu(event.position(), entries, cx));
            }))
        });
        // A grey window icon with a wide margin: tinted as light as the copy icon, and larger to match its size.
        let globe = icon(Source::Ui("windowicons/browser"), 20.0, Paint::Tint(0x00ff_ffff));
        let image = div().when(!has_fit, |image| image.opacity(0.5)).child(globe);
        let website = frame("website", has_fit).w(u(32.0)).child(image).when(has_fit, |button| {
            button.on_click(cx.listener(|this, _, _, cx| {
                let session = this.shared.session.read(cx);
                let fit = session.game().zip(session.simulation());
                if let Some(link) = fit.and_then(|(game, simulation)| game.to_link(simulation.fit())) {
                    this.shared.clients.browse(&link, cx);
                }
            }))
        });
        let buttons = div().flex_none().flex().gap(u(8.0)).mt(u(8.0));
        let copy = tip("copy-tip", "Copy", copy);
        buttons.child(save).child(import).child(copy).child(tip("website-tip", "Open on EVEShip.fit", website))
    }
}
