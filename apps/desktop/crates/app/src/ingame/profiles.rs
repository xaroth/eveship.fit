//! Which damage profile the ehp is for: the picker, its menu, and the form to make one.

use std::cell::Cell;
use std::rc::Rc;

use fitting::DamageProfile;
use gpui::{
    Bounds, ClickEvent, Context, Entity, IntoElement, Pixels, Render, SharedString, Subscription, Window, canvas, div,
    point, prelude::*, px, relative, rgb,
};
use gpui_base::input::{Input, InputEvent, InputState};

use crate::{
    damage_profiles::{Named, UNIFORM, amounts},
    layout::Shared,
    session::Session,
    theme,
    ui::{Reach, action, dialog, overlays::close, texture, tip, u},
};

const UNIFORM_NAME: &str = "Uniform";
const NAMES: [&str; 4] = ["EM", "Thermal", "Kinetic", "Explosive"];
const ICONS: [&str; 4] = [
    "classes/fitting/statsicons/emresistance",
    "classes/fitting/statsicons/thermalresistance",
    "classes/fitting/statsicons/kineticresistance",
    "classes/fitting/statsicons/explosiveresistance",
];

fn share_label(profile: &DamageProfile, damage: usize) -> String {
    let amounts = amounts(profile);
    let share = amounts[damage] / amounts.iter().sum::<f64>();
    format!("{}: {} % of incoming damage", NAMES[damage], (share * 100.0).round())
}

/// The four damage type icons, saying their share of `profile`.
pub fn damage_icons(profile: &DamageProfile) -> impl Iterator<Item = impl IntoElement + use<>> {
    let profile = *profile;
    (0..4).map(move |damage| {
        let icon = div().w(u(40.0)).pl(u(4.0)).child(texture(ICONS[damage], 22.0));
        tip(("damage-icon", damage), share_label(&profile, damage), icon)
    })
}

/// Each damage type's share of `profile`, against the largest one.
pub fn damage_shares(profile: &DamageProfile) -> impl Iterator<Item = impl IntoElement + use<>> {
    let profile = *profile;
    let largest = amounts(&profile).into_iter().fold(0.0, f64::max);
    (0..4).map(move |damage| {
        let share = (amounts(&profile)[damage] / largest) as f32;
        let bar = div()
            .w(u(40.0))
            .h(u(3.0))
            .bg(rgb(theme::RESISTANCE))
            .child(div().h_full().w(relative(share)).bg(rgb(theme::DAMAGE[damage])));
        tip(("damage-share", damage), share_label(&profile, damage), bar)
    })
}

/// The name of the profile in the header of the Defense section; click it to pick another.
pub struct Picker {
    shared: Shared,
    bounds: Rc<Cell<Bounds<Pixels>>>,
    /// Whether the menu was open when the button went down, which closes it.
    was_open: bool,
}

impl Picker {
    pub fn new(shared: Shared) -> Self {
        Self { shared, bounds: Rc::default(), was_open: false }
    }
}

impl Render for Picker {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let current = self.shared.session.read(cx).profiles().current();
        let name = current.map_or(UNIFORM_NAME.into(), |current| SharedString::from(current.name.clone()));
        let bounds = self.bounds.clone();
        let place = canvas(move |place, _, _| bounds.set(place), |_, (), _, _| ());
        div()
            .id("damage-profile")
            .reach()
            .relative()
            .flex()
            .items_center()
            .gap(u(4.0))
            .capture_any_mouse_down(
                cx.listener(|this, _, _, cx| this.was_open = this.shared.overlays.read(cx).has_popup()),
            )
            .on_click(cx.listener(|this, event, window, cx| {
                // The header would close the section.
                cx.stop_propagation();
                if this.was_open && matches!(event, ClickEvent::Mouse(_)) {
                    return;
                }
                let bounds = this.bounds.get();
                let at = point(bounds.right(), bounds.bottom() + px(3.0 * f32::from(window.rem_size())));
                let menu = cx.new(|_| Menu { shared: this.shared.clone() });
                this.shared.overlays.update(cx, |overlays, cx| overlays.open_popup(at, menu.into(), cx));
            }))
            .child(div().max_w(u(110.0)).truncate().child(name))
            .child(texture("shared/triangledown", 10.0))
            .child(place.absolute().left_0().top_0().size_full())
    }
}

struct Menu {
    shared: Shared,
}

fn item() -> gpui::Div {
    div().h(u(26.0)).px(u(8.0)).flex().items_center()
}

fn hovered(style: gpui::StyleRefinement) -> gpui::StyleRefinement {
    style.bg(rgb(theme::MENU_HOVER))
}

fn pick(shared: &Shared, index: usize, label: SharedString, name: Option<String>, pressed: bool) -> impl IntoElement {
    let shared = shared.clone();
    item()
        .id(("pick", index))
        .tab_index(0)
        .focus_visible(hovered)
        .hover(hovered)
        .flex_1()
        .min_w_0()
        .when(pressed, |item| item.text_color(rgb(theme::FLYABLE)))
        .child(div().truncate().child(label))
        .on_click(move |_, window, cx| {
            close(&shared.overlays, window, cx);
            let name = name.clone();
            shared.session.update(cx, |session, cx| session.change_profiles(|profiles| profiles.select(name), cx));
        })
}

impl Render for Menu {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let profiles = self.shared.session.read(cx).profiles();
        let current = profiles.current().map(|one| one.name.as_str());
        let customs = profiles.list().iter().enumerate().map(|(index, one)| {
            let (shared, editing) = (self.shared.clone(), one.clone());
            let edit = item()
                .id(("edit", index))
                .tab_index(0)
                .focus_visible(|style| hovered(style).opacity(1.0))
                .flex_none()
                .opacity(0.6)
                .hover(|style| hovered(style).opacity(1.0))
                .child(texture("eveicon/system_icons/edit_16px", 16.0))
                .on_click(move |_, window, cx| Form::open(&shared, Some(editing.clone()), window, cx));
            let name = SharedString::from(one.name.clone());
            let pressed = current == Some(one.name.as_str());
            div().flex().child(pick(&self.shared, index + 1, name, Some(one.name.clone()), pressed)).child(edit)
        });
        let shared = self.shared.clone();
        let new = item()
            .id("new-profile")
            .tab_index(0)
            .focus_visible(hovered)
            .hover(hovered)
            .child("New profile…")
            .on_click(move |_, window, cx| Form::open(&shared, None, window, cx));
        div()
            .min_w(u(172.0))
            .max_w(u(260.0))
            .bg(rgb(theme::MENU))
            .whitespace_nowrap()
            .child(pick(&self.shared, 0, UNIFORM_NAME.into(), None, current.is_none()))
            .children(customs)
            .child(div().h(u(1.0)).my(u(2.0)).bg(rgb(theme::BORDER)))
            .child(new)
    }
}

struct Form {
    shared: Shared,
    /// The name of the profile it changes; nothing for a new one.
    editing: Option<String>,
    name: Entity<InputState>,
    amounts: [Entity<InputState>; 4],
    _changes: Vec<Subscription>,
}

impl Form {
    fn open(shared: &Shared, editing: Option<Named>, window: &mut Window, cx: &mut gpui::App) {
        let form = cx.new(|cx| Self::new(shared.clone(), editing, window, cx));
        shared.overlays.update(cx, |overlays, cx| overlays.open_dialog(form.into(), cx));
    }

    fn new(shared: Shared, editing: Option<Named>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let profile = editing.as_ref().map_or(UNIFORM, |editing| editing.profile);
        let mut input = |value: String, cx: &mut Context<Self>| {
            cx.new(|cx| {
                let mut input = InputState::new(window, cx).default_value(value);
                input.set_editor_style(dialog::editor_style());
                input
            })
        };
        let editing = editing.map(|editing| editing.name);
        let name = input(editing.clone().unwrap_or_default(), cx);
        let amounts = amounts(&profile).map(|amount| input(amount.to_string(), cx));
        name.update(cx, |name, cx| name.focus(window, cx));
        let changes = std::iter::once(&name)
            .chain(&amounts)
            .map(|input| {
                cx.subscribe_in(input, window, |this, _, event, window, cx| match event {
                    InputEvent::PressEnter { .. } => this.save(window, cx),
                    _ => cx.notify(),
                })
            })
            .collect();
        Self { shared, editing, name, amounts, _changes: changes }
    }

    fn profile(&self, cx: &gpui::App) -> DamageProfile {
        let [em, thermal, kinetic, explosive] = self.amounts.each_ref().map(|input| {
            let amount = input.read(cx).value().trim().parse::<f64>().ok();
            amount.filter(|amount| amount.is_finite()).map_or(0.0, |amount| amount.max(0.0))
        });
        DamageProfile { em, explosive, kinetic, thermal }
    }

    /// The name to save under, and whether another has it.
    fn name(&self, session: &Session, cx: &gpui::App) -> (String, bool) {
        let name = self.name.read(cx).value().trim().to_owned();
        let taken = session.profiles().list().iter().any(|one| one.name == name);
        let clash = name == UNIFORM_NAME || (Some(&name) != self.editing.as_ref() && taken);
        (name, clash)
    }

    fn save(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let (name, clash) = self.name(self.shared.session.read(cx), cx);
        let profile = self.profile(cx);
        if name.is_empty() || clash || amounts(&profile) == [0.0; 4] {
            return;
        }
        let editing = self.editing.clone();
        self.shared.session.update(cx, |session, cx| {
            session.change_profiles(
                |profiles| {
                    let new = editing.is_none().then(|| name.clone());
                    profiles.save(Named { name, profile }, editing.as_deref());
                    if new.is_some() {
                        profiles.select(new);
                    }
                },
                cx,
            );
        });
        close(&self.shared.overlays, window, cx);
    }
}

impl Render for Form {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let (name, clash) = self.name(self.shared.session.read(cx), cx);
        let profile = self.profile(cx);
        let empty = amounts(&profile) == [0.0; 4];
        let on = !name.is_empty() && !clash && !empty;
        let inputs = self.amounts.iter().enumerate().map(|(damage, input)| {
            let field = div()
                .flex_1()
                .min_w_0()
                .px(u(2.0))
                .line_height(u(18.0))
                .border_1()
                .border_color(rgb(theme::INPUT_BORDER))
                .bg(rgb(theme::INPUT))
                .child(Input::new(input));
            div().flex().items_center().gap(u(2.0)).child(texture(ICONS[damage], 22.0)).child(field)
        });
        let shares = (!empty).then(|| damage_shares(&profile));
        let grid = div()
            .grid()
            .grid_cols(4)
            .gap_x(u(8.0))
            .gap_y(u(4.0))
            .mt(u(4.0))
            .children(inputs)
            .children(shares.into_iter().flatten());
        let delete = self.editing.clone().map(|editing| {
            let shared = self.shared.clone();
            action("delete", "Delete", true).mr_auto().text_color(rgb(theme::BAD)).on_click(move |_, window, cx| {
                close(&shared.overlays, window, cx);
                shared
                    .session
                    .update(cx, |session, cx| session.change_profiles(|profiles| profiles.remove(&editing), cx));
            })
        });
        let overlays = self.shared.overlays.clone();
        let cancel = action("cancel", "Cancel", true).on_click(move |_, window, cx| close(&overlays, window, cx));
        let save = action("save", "Save", on)
            .when(on, |save| save.on_click(cx.listener(|this, _, window, cx| this.save(window, cx))));
        let buttons = delete.into_iter().chain([cancel, save]).map(IntoElement::into_any_element);
        let title = if self.editing.is_some() { "Edit Damage Profile" } else { "New Damage Profile" };
        dialog::frame(
            title,
            div()
                .w(u(320.0))
                .child(div().text_color(rgb(theme::MUTED)).child("Name"))
                .child(dialog::field(Input::new(&self.name)))
                .children(clash.then(|| {
                    div().text_color(rgb(theme::BAD)).child(format!("There is already a profile named \"{name}\"."))
                }))
                .child(grid)
                .child(dialog::buttons(buttons).mt(u(4.0))),
        )
    }
}
