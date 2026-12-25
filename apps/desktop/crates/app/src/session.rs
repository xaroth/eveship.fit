use std::sync::Arc;
use std::time::Duration;

use anyhow::Result;
use fitting::{Character, Fit, Game, History, Simulation, Slot};
use gpui::{Context, EventEmitter, SharedString, Task};

use crate::{data::Data, saved::Saved, textures};

const NOTICE_TIME: Duration = Duration::from_secs(3);
const SAVED_TIME: Duration = Duration::from_secs(2);

/// Everything a layout shows, and what outlives switching to another one.
pub struct Session {
    data: Option<Data>,
    character: Arc<Character>,
    current: Option<Simulation>,
    /// What the fit would be, while the pointer is on something that changes it.
    preview: Option<Simulation>,
    history: History,
    saved: Saved,
    /// The type the pointer is on in a list.
    hovered: Option<i32>,
    notice: Option<SharedString>,
    clearing: Option<Task<()>>,
    /// While it says that the fit is saved.
    just_saved: Option<Task<()>>,
    revision: u64,
}

/// Asks to show what fits in a slot.
pub struct Browse(pub Slot);

impl EventEmitter<Browse> for Session {}

impl Session {
    pub fn new(saved: Saved) -> Self {
        Self {
            data: None,
            character: Arc::default(),
            current: None,
            preview: None,
            history: History::default(),
            saved,
            hovered: None,
            notice: None,
            clearing: None,
            just_saved: None,
            revision: 0,
        }
    }

    /// Continues with other data; what is open stays open.
    pub fn set_data(&mut self, data: Data, cx: &mut Context<Self>) {
        self.character = Arc::new(data.game.all_skills());
        self.preview = None;
        if let Some(current) = self.current.take() {
            self.current = Some(self.simulate(&data.game, current.fit().clone()));
        }
        let before = std::mem::replace(cx.default_global(), textures::Current(Some(data.textures.clone())));
        if let Some(before) = before.0 {
            before.forget_icons(cx);
        }
        self.data = Some(data);
        self.changed(cx);
    }

    pub fn data(&self) -> Option<&Data> {
        self.data.as_ref()
    }

    pub fn game(&self) -> Option<&Arc<Game>> {
        self.data.as_ref().map(|data| &data.game)
    }

    pub fn simulation(&self) -> Option<&Simulation> {
        self.current.as_ref()
    }

    /// With what the pointer is on, if that changes the fit.
    pub fn shown(&self) -> Option<&Simulation> {
        self.preview.as_ref().or(self.current.as_ref())
    }

    pub fn is_preview(&self) -> bool {
        self.preview.is_some()
    }

    pub fn history(&self) -> &History {
        &self.history
    }

    /// Goes up when the fit, the data or what is saved changes.
    pub fn revision(&self) -> u64 {
        self.revision
    }

    fn simulate(&self, game: &Arc<Game>, fit: Fit) -> Simulation {
        Simulation::new(game.clone(), fit, self.character.clone())
    }

    fn changed(&mut self, cx: &mut Context<Self>) {
        self.revision += 1;
        cx.notify();
    }

    fn set_current(&mut self, fit: Fit, cx: &mut Context<Self>) {
        if let Some(data) = &self.data {
            self.current = Some(self.simulate(&data.game, fit));
            self.preview = None;
            self.changed(cx);
        }
    }

    pub fn open(&mut self, fit: Fit, cx: &mut Context<Self>) {
        self.set_current(fit, cx);
        // As the simulation has it, with a mode for a ship that needs one.
        if let Some(current) = &self.current {
            self.history.push(current.fit().clone());
        }
    }

    /// Opens a fit in any format; keeps the one that is open when it cannot be read.
    pub fn import(&mut self, text: &str, cx: &mut Context<Self>) -> Result<()> {
        if let Some(data) = &self.data {
            let fit = data.game.import(text, Character::default())?;
            self.open(fit, cx);
        }
        Ok(())
    }

    /// Changes the open fit; nothing happens when the change gives nothing.
    pub fn edit(&mut self, change: impl FnOnce(&Simulation) -> Option<Fit>, cx: &mut Context<Self>) {
        if let Some(fit) = self.current.as_ref().and_then(change) {
            self.open(fit, cx);
        }
        self.hovered = None;
        self.hold_notice(None, cx);
    }

    pub fn preview(&mut self, change: impl FnOnce(&Simulation) -> Option<Fit>, cx: &mut Context<Self>) {
        let preview = self.current.as_ref().and_then(|current| Some(current.of(change(current)?)));
        if preview.is_some() || self.preview.is_some() {
            self.preview = preview;
            cx.notify();
        }
    }

    pub fn clear_preview(&mut self, cx: &mut Context<Self>) {
        self.preview(|_| None, cx);
        self.hold_notice(None, cx);
    }

    pub fn go_to(&mut self, position: usize, cx: &mut Context<Self>) {
        if let Some(fit) = self.history.go_to(position).cloned() {
            self.set_current(fit, cx);
        }
    }

    /// Shows what fitting a type does while the pointer is on it, or why it does not fit.
    pub fn hover_type(&mut self, type_id: i32, over: bool, cx: &mut Context<Self>) {
        if over {
            self.hovered = Some(type_id);
            self.try_type(type_id, None, cx);
        } else if self.hovered == Some(type_id) {
            self.hovered = None;
            self.clear_preview(cx);
        }
    }

    pub fn try_type(&mut self, type_id: i32, target: Option<Slot>, cx: &mut Context<Self>) {
        self.preview(|current| current.with_type(type_id, target), cx);
        self.hold_notice(self.refusal(type_id), cx);
    }

    /// Fits a type, or tells for a while why it does not.
    pub fn fit_type(&mut self, type_id: i32, target: Option<Slot>, cx: &mut Context<Self>) {
        let refusal = self.refusal(type_id);
        self.edit(|current| current.with_type(type_id, target), cx);
        if refusal.is_some() {
            self.hold_notice(refusal, cx);
            self.clearing = Some(cx.spawn(async move |this, cx| {
                cx.background_executor().timer(NOTICE_TIME).await;
                let _ = this.update(cx, |this, cx| this.hold_notice(None, cx));
            }));
        }
    }

    fn refusal(&self, type_id: i32) -> Option<SharedString> {
        Some(self.current.as_ref()?.refusal(type_id)?.to_string().into())
    }

    fn hold_notice(&mut self, notice: Option<SharedString>, cx: &mut Context<Self>) {
        self.clearing = None;
        if self.notice != notice {
            self.notice = notice;
            cx.notify();
        }
    }

    pub fn notice(&self) -> Option<SharedString> {
        self.notice.clone()
    }

    pub fn browse(&mut self, slot: Slot, cx: &mut Context<Self>) {
        cx.emit(Browse(slot));
    }

    pub fn saved(&self) -> &Saved {
        &self.saved
    }

    pub fn save(&mut self, fit: Fit, cx: &mut Context<Self>) -> Result<()> {
        self.saved.save(fit)?;
        self.just_saved = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(SAVED_TIME).await;
            let _ = this.update(cx, |this, cx| {
                this.just_saved = None;
                cx.notify();
            });
        }));
        self.changed(cx);
        Ok(())
    }

    pub fn is_just_saved(&self) -> bool {
        self.just_saved.is_some()
    }

    pub fn remove_saved(&mut self, fit: &Fit, cx: &mut Context<Self>) -> Result<()> {
        self.saved.remove(fit)?;
        self.changed(cx);
        Ok(())
    }
}
