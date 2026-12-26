use fitting::{Placement, Rack, Slot};
use gpui::{Context, ElementId, IntoElement, SharedString, div, prelude::*, rgb};

use super::{Browser, Listing};
use crate::{
    textures::{Paint, Source},
    theme,
    ui::{Reach, icon, texture, tip, u},
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Filter {
    Saved,
    CurrentHull,
    Low,
    Medium,
    High,
    RigAndSubsystem,
    Service,
    Drones,
    /// What the hull can fit.
    Hull,
    Implants,
    Boosters,
    /// What the character can use.
    Skills,
}

/// What is pressed in a tab.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Filters {
    pressed: Vec<Filter>,
    /// Shows only the charges of it.
    pub module: Option<i32>,
    /// Shows the implants by slot, and not by market group.
    pub by_slot: bool,
}

impl Filters {
    pub fn has(&self, filter: Filter) -> bool {
        self.pressed.contains(&filter)
    }

    pub fn show_only(&mut self, filters: &[Filter]) {
        self.pressed = filters.to_vec();
    }

    fn toggle(&mut self, filter: Filter) {
        match self.pressed.iter().position(|&one| one == filter) {
            Some(index) => {
                self.pressed.swap_remove(index);
            }
            None => self.pressed.push(filter),
        }
    }

    /// Whether an item goes in any of the places that are pressed; anything does when none are.
    pub fn takes(&self, placement: impl FnOnce() -> Option<Placement>) -> bool {
        let mut places = self.pressed.iter().filter(|filter| filter.is_place()).peekable();
        places.peek().is_none() || placement().and_then(of_placement).is_some_and(|own| places.any(|one| *one == own))
    }
}

impl Filter {
    fn is_place(self) -> bool {
        !matches!(self, Self::Saved | Self::CurrentHull | Self::Hull | Self::Skills)
    }
}

pub fn of_rack(rack: Rack) -> Option<Filter> {
    of_placement(Placement::Rack(rack))
}

fn of_placement(placement: Placement) -> Option<Filter> {
    Some(match placement {
        Placement::Rack(Rack::Low) => Filter::Low,
        Placement::Rack(Rack::Medium) => Filter::Medium,
        Placement::Rack(Rack::High) => Filter::High,
        Placement::Rack(Rack::Rig | Rack::Subsystem) | Placement::Slot(Slot::Subsystem(_)) => Filter::RigAndSubsystem,
        Placement::Rack(Rack::Service) => Filter::Service,
        Placement::DroneBay | Placement::FighterBay => Filter::Drones,
        Placement::Slot(Slot::Implant(_)) => Filter::Implants,
        Placement::Slot(Slot::Booster(_)) => Filter::Boosters,
        _ => return None,
    })
}

/// One of the buttons below the search.
struct Toggle {
    id: ElementId,
    source: Source,
    label: SharedString,
    pressed: bool,
    /// Off for what this app cannot do, or not now.
    on: bool,
}

impl Toggle {
    fn new(source: Source, label: &'static str) -> Self {
        Self { id: label.into(), source, label: label.into(), pressed: false, on: true }
    }

    fn missing(source: Source, label: &'static str) -> Self {
        let text = format!("{label} (not implemented yet)");
        Self { label: text.into(), on: false, ..Self::new(source, label) }
    }

    fn draw(self) -> gpui::Stateful<gpui::Div> {
        // Of these the website shows a grey picture, and of the others a sign.
        let is_picture = matches!(self.source, Source::Type(_) | Source::MarketGroup(_));
        let paint = match self.pressed {
            true => Paint::Multiply(theme::BUTTON_ACTIVE_EDGE),
            false if is_picture => Paint::Grey,
            false => Paint::Plain,
        };
        let image = icon(self.source, if is_picture { 22.0 } else { 32.0 }, paint);
        let edge = if self.pressed { rgb(theme::BUTTON_ACTIVE_EDGE) } else { theme::alpha(0, 0.0) };
        div()
            .id(self.id)
            .when(self.on, |toggle| toggle.reach())
            .relative()
            .size(u(32.0))
            .flex()
            .items_center()
            .justify_center()
            .border_1()
            .border_color(edge)
            .when(!self.on, |toggle| toggle.opacity(0.4))
            .child(div().when(is_picture, |image| image.opacity(0.7)).child(image))
            .when(self.pressed, |toggle| {
                toggle.child(
                    div()
                        .absolute()
                        .right_0()
                        .bottom_0()
                        .size(u(12.0))
                        .flex()
                        .items_center()
                        .justify_center()
                        .bg(rgb(theme::BUTTON_ACTIVE))
                        .child(texture("eveicon/system_icons/checkmark_16px", 10.0)),
                )
            })
    }
}

impl Browser {
    pub(super) fn filters(&self, cx: &Context<Self>) -> impl IntoElement + use<> {
        let session = self.shared.session.read(cx);
        let current = session.simulation();
        let filters = &self.page().filters;
        let toggle = |filter: Filter, source: Source, label: &'static str| {
            let toggle = Toggle { pressed: filters.has(filter), ..Toggle::new(source, label) };
            (toggle, Some(filter))
        };
        let of_hull = |filter: Filter, source: Source, label: &'static str| {
            let on = current.is_some();
            (Toggle { on, pressed: on && filters.has(filter), ..Toggle::new(source, label) }, Some(filter))
        };
        let missing = |source: Source, label: &'static str| (Toggle::missing(source, label), None);
        let skills = || toggle(Filter::Skills, Source::Ui("classes/fitting/filtericonskills"), "Skills");
        let toggles = match self.listing {
            Listing::Hulls => vec![
                toggle(Filter::Saved, Source::Ui("windowicons/browser"), "Saved Fittings"),
                missing(Source::Ui("windowicons/member"), "Personal Fittings"),
                missing(Source::Ui("windowicons/corporation"), "Corporation Fittings"),
                missing(Source::Ui("classes/fitting/tabcommunityfits"), "Community Fittings"),
                missing(Source::Ui("classes/fitting/taballiancefits"), "Alliance Fittings"),
                of_hull(Filter::CurrentHull, Source::Ui("classes/fitting/tabfittings"), "Current Hull"),
                skills(),
            ],
            Listing::Modules => {
                let has_services = current.is_some_and(|current| current.slots(Rack::Service) > 0);
                let service =
                    || toggle(Filter::Service, Source::Ui("classes/fitting/stationserviceslot"), "Service Slot");
                let mut toggles = vec![
                    toggle(Filter::Low, Source::Ui("classes/fitting/filtericonlowslot"), "Low Slot"),
                    toggle(Filter::Medium, Source::Ui("classes/fitting/filtericonmediumslot"), "Mid Slot"),
                    toggle(Filter::High, Source::Ui("classes/fitting/filtericonhighslot"), "High Slot"),
                    toggle(
                        Filter::RigAndSubsystem,
                        Source::Ui("classes/fitting/filtericonrigslot"),
                        "Rig & Subsystem Slots",
                    ),
                ];
                toggles.extend(has_services.then(service));
                toggles.extend([
                    toggle(Filter::Drones, Source::Ui("classes/fitting/filtericondrones"), "Drones"),
                    of_hull(Filter::Hull, Source::Ui("windowicons/ships"), "Hull Restrictions"),
                    missing(Source::Ui("classes/fitting/filtericonresources"), "Resources"),
                    skills(),
                ]);
                toggles
            }
            Listing::Charges => {
                let picked = self.picked_module(session);
                let modules = current.map(|current| current.charged_modules()).unwrap_or_default();
                let toggles = modules.into_iter().map(|module| {
                    let name = current.and_then(|current| current.game().type_name(module)).unwrap_or("Unknown");
                    let pressed = picked == Some(module);
                    let toggle = Toggle {
                        id: ("module", module as usize).into(),
                        source: Source::Type(module),
                        label: name.to_owned().into(),
                        pressed,
                        on: true,
                    };
                    let click = cx.listener(move |this, _, _, cx| {
                        let page = this.page_mut();
                        page.filters.module = (!pressed).then_some(module);
                        page.open.clear();
                        cx.notify();
                    });
                    tip(("module-tip", module as usize), toggle.label.clone(), toggle.draw().on_click(click))
                });
                return row().children(toggles.collect::<Vec<_>>());
            }
            Listing::Implants => vec![
                toggle(Filter::Implants, Source::Ui("windowicons/augmentations"), "Implants"),
                toggle(Filter::Boosters, Source::MarketGroup(977), "Boosters"),
                skills(),
            ],
        };
        let toggles = toggles.into_iter().map(|(toggle, filter)| {
            let click = filter.filter(|_| toggle.on).map(|filter| {
                cx.listener(move |this, _, _, cx| {
                    this.page_mut().filters.toggle(filter);
                    cx.notify();
                })
            });
            let label = toggle.label.clone();
            let id = SharedString::from(format!("{label}-tip"));
            tip(id, label, toggle.draw().when_some(click, |button, click| button.on_click(click)))
        });
        row().children(toggles.collect::<Vec<_>>())
    }
}

fn row() -> gpui::Div {
    div().flex_none().flex().gap(u(4.0)).h(u(32.0)).mt(u(4.0))
}
