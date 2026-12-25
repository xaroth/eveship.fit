//! The tab to roll like an item pasted from Pyfa. Looking one up in game needs ESI, which is not there yet.

use fitting::{Game, parse_item_link};
use gpui::{AppContext as _, Context, Div, Window, div, prelude::*, rgb};
use gpui_base::input::{InputEvent, Textarea, TextareaState};

use super::{Card, Tab};
use crate::{
    theme,
    ui::{action, dialog, u},
};

impl Card {
    pub(super) fn show(&mut self, tab: Tab, window: &mut Window, cx: &mut Context<Self>) {
        self.tab = tab;
        self.picking = None;
        self.error = None;
        self.text = None;
        if tab == Tab::Import {
            let session = self.shared.session.read(cx);
            let example = session
                .simulation()
                .and_then(|current| Some(current.game().mutation_text(&self.shown(current)?.fitted)));
            let text = cx.new(|cx| {
                let mut area = TextareaState::new(window, cx).rows(5).placeholder(example.unwrap_or_default());
                area.set_editor_style(dialog::editor_style());
                area
            });
            let changes = cx.subscribe(&text, |this, _, event, cx| {
                if matches!(event, InputEvent::Change) {
                    this.error = None;
                    cx.notify();
                }
            });
            self.text = Some((text, changes));
        }
        cx.notify();
    }

    /// Rolls like what is pasted, when that is the same module or drone.
    fn apply(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some((text, _)) = &self.text else { return };
        let text = text.read(cx).value();
        let session = self.shared.session.read(cx);
        let Some(current) = session.simulation() else { return };
        let game = current.game();
        let (Some(roll), Some(shown)) = (game.parse_mutation_text(&text), self.shown(current)) else { return };
        if roll.base != shown.fitted.base {
            let name = |type_id| game.type_name(type_id).unwrap_or("Unknown");
            self.error = Some(format!("That is a {}, not a {}", name(roll.base), name(shown.fitted.base)).into());
            cx.notify();
            return;
        }
        let mutaplasmid = roll.mutaplasmid;
        self.commit(mutaplasmid, move |_, _| roll.clone(), cx);
        self.show(Tab::Attributes, window, cx);
    }

    pub(super) fn import(&self, game: &Game, cx: &mut Context<Self>) -> Div {
        let Some((text, _)) = &self.text else { return div() };
        let value = text.read(cx).value();
        let pasted = game.parse_mutation_text(&value).is_some();
        let linked = !pasted && parse_item_link(&value).is_some();
        let apply = action("mutate-apply", "Apply", pasted)
            .h(u(27.0))
            .px(u(12.0))
            .when(pasted, |button| button.on_click(cx.listener(|this, _, window, cx| this.apply(window, cx))));
        div()
            .child("Paste the item from Pyfa or its item link from EVE, or type its type ID and item ID.")
            .child(dialog::field(Textarea::new(text)))
            .child(div().flex().child(apply))
            .when(linked, |form| {
                form.child(div().text_color(rgb(theme::MUTED)).child("Item links (not implemented yet)"))
            })
            .children(self.error.clone().map(|error| div().text_color(rgb(theme::VIOLATION_ERROR)).child(error)))
    }
}
