use std::path::{Path, PathBuf};
use std::sync::Arc;

use anyhow::{Context as _, Result};
use assets::Assets;
use fitting::Game;
use gpui::{
    AnyElement, App, ClipboardItem, Context, Entity, FocusHandle, KeyBinding, SharedString, Window, actions, div,
    prelude::*, px, rgb,
};

use crate::{ingame::Ingame, session::Session, theme};

actions!(eveship_fit, [Paste]);

pub fn bind_keys(cx: &mut App) {
    let paste = if cfg!(target_os = "macos") { "cmd-v" } else { "ctrl-v" };
    cx.bind_keys([KeyBinding::new(paste, Paste, None)]);
}

enum Stage {
    Loading,
    Failed(SharedString),
    Ready { session: Entity<Session>, layout: Entity<Ingame> },
}

/// The content of the window: a layout, once the data is there.
pub struct Root {
    cache: PathBuf,
    focus: FocusHandle,
    stage: Stage,
}

impl Root {
    pub fn new(cache: PathBuf, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let focus = cx.focus_handle();
        focus.focus(window, cx);
        let mut this = Self { cache, focus, stage: Stage::Loading };
        this.load(cx);
        this
    }

    fn load(&mut self, cx: &mut Context<Self>) {
        self.stage = Stage::Loading;
        cx.notify();
        let cache = self.cache.clone();
        let loading = cx.background_spawn(async move { load(&cache) });
        cx.spawn(async move |this, cx| {
            let loaded = loading.await;
            this.update(cx, |this, cx| {
                this.stage = match loaded {
                    Ok((assets, game)) => {
                        let session = cx.new(|_| Session::new(game));
                        let layout = cx.new(|cx| Ingame::new(session.clone(), assets, cx));
                        Stage::Ready { session, layout }
                    }
                    Err(error) => Stage::Failed(format!("{error:#}").into()),
                };
                cx.notify();
            })
        })
        .detach();
    }

    fn paste(&mut self, cx: &mut Context<Self>) {
        let text = cx.read_from_clipboard().as_ref().and_then(ClipboardItem::text);
        if let (Stage::Ready { session, .. }, Some(text)) = (&self.stage, text) {
            session.update(cx, |session, cx| session.open(&text, cx));
        }
    }

    #[cfg(test)]
    pub fn layout(&self) -> Option<&Entity<Ingame>> {
        match &self.stage {
            Stage::Ready { layout, .. } => Some(layout),
            _ => None,
        }
    }
}

fn load(cache: &Path) -> Result<(Arc<Assets>, Arc<Game>)> {
    let assets = Assets::load(cache)?;
    let game = Game::new(assets.sde()?, assets.names()?).ok().context("the SDE is damaged")?;
    Ok((Arc::new(assets), Arc::new(game)))
}

impl Render for Root {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let message = |title: &'static str, detail: SharedString| {
            div()
                .size_full()
                .flex()
                .flex_col()
                .items_center()
                .justify_center()
                .gap_2()
                .child(div().text_size(px(18.0)).child(title))
                .child(div().text_color(rgb(theme::MUTED)).child(detail))
        };
        let content: AnyElement = match &self.stage {
            Stage::Loading => {
                message("Loading EVE's data", "The first start downloads about 80 MB".into()).into_any_element()
            }
            Stage::Failed(error) => message("Could not load EVE's data", error.clone())
                .child(
                    crate::ingame::button("retry", "Try again").on_click(cx.listener(|this, _, _, cx| this.load(cx))),
                )
                .into_any_element(),
            Stage::Ready { layout, .. } => layout.clone().into_any_element(),
        };
        div()
            .track_focus(&self.focus)
            .on_action(cx.listener(|this, _: &Paste, _, cx| this.paste(cx)))
            .size_full()
            .bg(rgb(theme::BACKGROUND))
            .text_color(rgb(theme::TEXT))
            .text_size(px(13.0))
            .child(content)
    }
}
