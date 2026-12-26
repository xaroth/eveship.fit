use std::sync::Arc;
use std::time::Duration;

use anyhow::Result;
use fitting::{Character, Fit, Game, History, RollKind, Simulation, Slot, Subject};
use gpui::{Bounds, Context, EventEmitter, Pixels, SharedString, Task};

use crate::{damage_profiles::DamageProfiles, data::Data, saved::Saved, tabs::Tabs, textures};

const NOTICE_TIME: Duration = Duration::from_secs(3);
const SAVED_TIME: Duration = Duration::from_secs(2);

/// Everything a layout shows, and what outlives switching to another one.
pub struct Session {
    data: Option<Data>,
    character: Arc<Character>,
    /// The open fits. All else here is of the one that is shown, or shared.
    tabs: Tabs,
    /// What the fit would be, while the pointer is on something that changes it.
    preview: Option<Simulation>,
    saved: Saved,
    profiles: DamageProfiles,
    /// The type the pointer is on in a list.
    hovered: Option<i32>,
    notice: Option<SharedString>,
    clearing: Option<Task<()>>,
    /// While it says that the fit is saved.
    just_saved: Option<Task<()>>,
    revision: u64,
    /// Where the window to mutate in is, so what closes on a click elsewhere leaves those in it.
    pub popup: Bounds<Pixels>,
}

/// Another tab is shown, so what belongs to the one before closes.
pub struct Switched;

impl EventEmitter<Switched> for Session {}

/// Asks to show what fits in a slot.
pub struct Browse(pub Slot);

impl EventEmitter<Browse> for Session {}

/// Asks to open the fighter bay.
pub struct ManageFighters;

impl EventEmitter<ManageFighters> for Session {}

/// A fitted module, the drones mutated from a type, or an item in the cargo.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mutating {
    Slot(Slot),
    Drones(i32),
    Cargo { at: usize, base: i32 },
}

/// Asks for the window to mutate in, beside what asked for it; with `left`, it goes left of it.
#[derive(Clone, Copy, Debug)]
pub struct Mutate {
    pub target: Mutating,
    pub anchor: Bounds<Pixels>,
    pub left: bool,
}

impl EventEmitter<Mutate> for Session {}

/// Asks to show what a type is, beside what asked for it; with `left`, the card goes left of it.
#[derive(Clone, Copy, Debug)]
pub struct ShowInfo {
    pub type_id: i32,
    pub subject: Subject,
    pub anchor: Bounds<Pixels>,
    pub left: bool,
}

impl EventEmitter<ShowInfo> for Session {}

impl Session {
    pub fn new(saved: Saved, profiles: DamageProfiles) -> Self {
        Self {
            data: None,
            character: Arc::default(),
            tabs: Tabs::default(),
            preview: None,
            saved,
            profiles,
            hovered: None,
            notice: None,
            clearing: None,
            just_saved: None,
            revision: 0,
            popup: Bounds::default(),
        }
    }

    /// Continues with other data; what is open stays open.
    pub fn set_data(&mut self, data: Data, cx: &mut Context<Self>) {
        self.character = Arc::new(data.game.all_skills());
        self.preview = None;
        self.tabs.outdate_hidden();
        if let Some(fit) = self.simulation().map(|current| current.fit().clone()) {
            self.tabs.active_mut().simulation = Some(self.simulate(&data.game, fit));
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
        self.tabs.active().simulation.as_ref()
    }

    /// With what the pointer is on, if that changes the fit.
    pub fn shown(&self) -> Option<&Simulation> {
        self.preview.as_ref().or(self.simulation())
    }

    pub fn is_preview(&self) -> bool {
        self.preview.is_some()
    }

    pub fn history(&self) -> &History {
        &self.tabs.active().history
    }

    pub fn tabs(&self) -> &Tabs {
        &self.tabs
    }

    /// Opens, closes, moves or shows tabs.
    pub fn change_tabs(&mut self, change: impl FnOnce(&mut Tabs), cx: &mut Context<Self>) {
        let before = self.tabs.active().id;
        change(&mut self.tabs);
        let shown = self.tabs.active();
        if shown.id != before {
            if let Some((data, fit)) = self.data.as_ref().zip(shown.fit()).filter(|_| shown.simulation.is_none()) {
                let simulation = self.simulate(&data.game, fit.clone());
                self.tabs.active_mut().simulation = Some(simulation);
            }
            self.hovered = None;
            self.just_saved = None;
            self.clear_preview(cx);
            cx.emit(Switched);
        }
        self.changed(cx);
    }

    /// Goes up when the fit, the data or what is saved changes.
    pub fn revision(&self) -> u64 {
        self.revision
    }

    fn simulate(&self, game: &Arc<Game>, fit: Fit) -> Simulation {
        let profile = self.profiles.current().map(|one| one.profile);
        Simulation::under(game.clone(), fit, self.character.clone(), profile)
    }

    fn changed(&mut self, cx: &mut Context<Self>) {
        self.revision += 1;
        cx.notify();
    }

    fn set_current(&mut self, fit: Fit, cx: &mut Context<Self>) {
        if let Some(data) = &self.data {
            self.tabs.active_mut().simulation = Some(self.simulate(&data.game, fit));
            self.preview = None;
            self.changed(cx);
        }
    }

    pub fn open(&mut self, fit: Fit, cx: &mut Context<Self>) {
        self.set_current(fit, cx);
        // As the simulation has it, with a mode for a ship that needs one.
        let shown = self.tabs.active_mut();
        if let Some(current) = &shown.simulation {
            shown.history.push(current.fit().clone());
        }
    }

    pub fn open_in_new_tab(&mut self, fit: Fit, cx: &mut Context<Self>) {
        self.change_tabs(Tabs::add, cx);
        self.open(fit, cx);
    }

    /// Opens a fit in any format, in a new tab unless the one that is shown is empty.
    pub fn import(&mut self, text: &str, cx: &mut Context<Self>) -> Result<()> {
        if let Some(data) = &self.data {
            let fit = data.game.import(text, Character::default())?;
            if self.simulation().is_some() {
                self.open_in_new_tab(fit, cx);
            } else {
                self.open(fit, cx);
            }
        }
        Ok(())
    }

    /// Changes the open fit; nothing happens when the change gives nothing.
    pub fn edit(&mut self, change: impl FnOnce(&Simulation) -> Option<Fit>, cx: &mut Context<Self>) {
        if let Some(fit) = self.simulation().and_then(change) {
            self.open(fit, cx);
        }
        self.hovered = None;
        self.hold_notice(None, cx);
    }

    pub fn preview(&mut self, change: impl FnOnce(&Simulation) -> Option<Fit>, cx: &mut Context<Self>) {
        let preview = self.simulation().and_then(|current| Some(current.of(change(current)?)));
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
        if let Some(fit) = self.tabs.active_mut().history.go_to(position).cloned() {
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

    /// As `hover_type`, for a type in the cargo.
    pub fn hover_stored(&mut self, type_id: i32, over: bool, cx: &mut Context<Self>) {
        if over {
            self.hovered = Some(type_id);
            self.try_stored(Slot::Cargo, type_id, None, cx);
        } else if self.hovered == Some(type_id) {
            self.hovered = None;
            self.clear_preview(cx);
        }
    }

    /// As `try_type`, with an item out of a bay.
    pub fn try_stored(&mut self, bay: Slot, type_id: i32, target: Option<Slot>, cx: &mut Context<Self>) {
        self.preview(|current| current.with_type_from(bay, type_id, target), cx);
        self.hold_notice(self.refusal(type_id), cx);
    }

    /// Fits a type, or tells for a while why it does not.
    pub fn fit_type(&mut self, type_id: i32, target: Option<Slot>, cx: &mut Context<Self>) {
        self.fit_or_tell(type_id, |current| current.with_type(type_id, target), cx);
    }

    /// As `fit_type`, with an item out of a bay.
    pub fn fit_stored(&mut self, bay: Slot, type_id: i32, target: Option<Slot>, cx: &mut Context<Self>) {
        self.fit_or_tell(type_id, |current| current.with_type_from(bay, type_id, target), cx);
    }

    /// As `try_stored`, with a mutated item, by its place in the fit and its type; with `keep`, it also stays.
    pub fn try_item(&mut self, at: usize, type_id: i32, target: Option<Slot>, keep: bool, cx: &mut Context<Self>) {
        self.preview(|current| current.with_bay_item(at, target, keep), cx);
        self.hold_notice(self.refusal(type_id), cx);
    }

    /// As `fit_stored`, with a mutated item.
    pub fn fit_item(&mut self, at: usize, type_id: i32, target: Option<Slot>, keep: bool, cx: &mut Context<Self>) {
        self.fit_or_tell(type_id, |current| current.with_bay_item(at, target, keep), cx);
    }

    /// Fits a type as the mutation at the base values, and asks for the window to mutate it in, beside `anchor`.
    pub fn fit_mutated(&mut self, type_id: i32, anchor: Bounds<Pixels>, cx: &mut Context<Self>) {
        if self.refusal(type_id).is_some() {
            return self.tell_refusal(type_id, cx);
        }
        let Some(current) = self.simulation() else { return };
        let game = current.game();
        let Some(&mutaplasmid) = game.mutaplasmids_of(type_id).first() else { return };
        let roll = game.roll_mutation(type_id, mutaplasmid, RollKind::Base);
        let Some((fit, at)) = current.with_mutated(&roll, None) else { return };
        let target = match fit.items[at].slot {
            Slot::DroneBay => Mutating::Drones(type_id),
            slot => Mutating::Slot(slot),
        };
        self.edit(|_| Some(fit), cx);
        cx.emit(Mutate { target, anchor, left: false });
    }

    /// Says why a type does not fit, until told `None`.
    pub fn hold_refusal(&mut self, type_id: Option<i32>, cx: &mut Context<Self>) {
        self.hold_notice(type_id.and_then(|type_id| self.refusal(type_id)), cx);
    }

    /// Says for a while why a type does not fit.
    pub fn tell_refusal(&mut self, type_id: i32, cx: &mut Context<Self>) {
        self.fit_or_tell(type_id, |_| None, cx);
    }

    fn fit_or_tell(&mut self, type_id: i32, change: impl FnOnce(&Simulation) -> Option<Fit>, cx: &mut Context<Self>) {
        let refusal = self.refusal(type_id);
        self.edit(change, cx);
        if refusal.is_some() {
            self.hold_notice(refusal, cx);
            self.clearing = Some(cx.spawn(async move |this, cx| {
                cx.background_executor().timer(NOTICE_TIME).await;
                let _ = this.update(cx, |this, cx| this.hold_notice(None, cx));
            }));
        }
    }

    fn refusal(&self, type_id: i32) -> Option<SharedString> {
        Some(self.simulation()?.refusal(type_id)?.to_string().into())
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

    /// Changes the open fit to what a pasted mutated module or drone makes of it. Nothing for other text, and `false`
    /// for one that does not fit.
    pub fn paste_mutation(&mut self, text: &str, cx: &mut Context<Self>) -> Option<bool> {
        let current = self.simulation()?;
        let roll = current.game().parse_mutation_text(text)?;
        let fit = current.with_mutated(&roll, None).map(|(fit, _)| fit);
        let fits = fit.is_some();
        self.edit(|_| fit, cx);
        Some(fits)
    }

    pub fn browse(&mut self, slot: Slot, cx: &mut Context<Self>) {
        cx.emit(Browse(slot));
    }

    pub fn manage_fighters(&mut self, cx: &mut Context<Self>) {
        cx.emit(ManageFighters);
    }

    pub fn profiles(&self) -> &DamageProfiles {
        &self.profiles
    }

    /// Picks, saves or removes a damage profile; like the character, not an edit of the fit.
    pub fn change_profiles(&mut self, change: impl FnOnce(&mut DamageProfiles), cx: &mut Context<Self>) {
        change(&mut self.profiles);
        self.tabs.outdate_hidden();
        if let Some(current) = self.simulation() {
            let simulation = self.simulate(current.game(), current.fit().clone());
            self.tabs.active_mut().simulation = Some(simulation);
            self.preview = None;
        }
        self.changed(cx);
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
