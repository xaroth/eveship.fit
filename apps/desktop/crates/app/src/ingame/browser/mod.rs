//! The panel to find hulls, fits, modules, charges and implants in.

mod actions;
mod filters;
mod keys;
mod tree;

use std::collections::HashSet;
use std::rc::Rc;

use fitting::{Fit, Game, Icon, Key, Node, Rack, Slot, Subject, Tab};
use gpui::{
    AnyElement, App, ClickEvent, Context, Div, Entity, FocusHandle, FontWeight, IntoElement, MouseButton,
    MouseDownEvent, ScrollHandle, SharedString, Stateful, Subscription, Window, canvas, div, point, prelude::*, px,
    relative, rgb,
};
use gpui_base::input::{Input, InputEvent, InputState};

use super::{
    bonuses,
    dragged::Dragged,
    info::{self, Side},
    save,
    statistics::fill,
};
use crate::{
    layout::Shared,
    root::{FocusNext, FocusPrevious},
    session::{Browse, Session},
    textures::{Paint, Source},
    theme,
    ui::{
        Entry, Place, Reach, dialog::editor_style, icon, measure, outline, scrollbar, texture, tip, tip_with,
        type_icon, u,
    },
};
use filters::{Filter, Filters};
use keys::Cursor;
use tree::{Kind, Leaves, Opened, Row};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Listing {
    Hulls,
    Modules,
    Charges,
    Implants,
}

const LISTINGS: [(Listing, &str, &str); 4] = [
    (Listing::Hulls, "Hulls & Fits", "No hulls found"),
    (Listing::Modules, "Modules", "No modules found"),
    (Listing::Charges, "Charges", "No charges found"),
    (Listing::Implants, "Implants", "No implants found"),
];

/// A tab, which keeps what was searched, pressed and opened in it.
struct Page {
    search: Entity<InputState>,
    filters: Filters,
    open: HashSet<Opened>,
    scroll: ScrollHandle,
    /// The groups found, and what for.
    found: Option<(Query, Rc<Vec<Node>>)>,
    _changes: Subscription,
}

#[derive(Clone, PartialEq)]
struct Query {
    text: String,
    filters: Filters,
    revision: u64,
}

pub struct Browser {
    shared: Shared,
    listing: Listing,
    pages: [Page; 4],
    /// To scroll to once it is drawn.
    reveal: Option<Opened>,
    tree_focus: FocusHandle,
    cursor: Option<Cursor>,
    _requests: Subscription,
}

impl Browser {
    pub fn new(shared: Shared, window: &mut Window, cx: &mut Context<Self>) -> Self {
        cx.observe(&shared.session, |_, _, cx| cx.notify()).detach();
        let requests = cx.subscribe(&shared.session, |this, _, Browse(slot), cx| this.show_slot(*slot, cx));
        let pages = LISTINGS.map(|_| {
            let search = cx.new(|cx| {
                let mut input = InputState::new(window, cx).placeholder("Search");
                input.set_editor_style(editor_style());
                input
            });
            let changes = cx.subscribe(&search, |this, _, event, cx| {
                if matches!(event, InputEvent::Change) {
                    this.shared.session.update(cx, |session, cx| session.clear_preview(cx));
                    this.page_mut().scroll.set_offset(point(px(0.0), px(0.0)));
                    cx.notify();
                }
            });
            Page {
                search,
                filters: Filters::default(),
                open: HashSet::new(),
                scroll: ScrollHandle::new(),
                found: None,
                _changes: changes,
            }
        });
        let tree_focus = cx.focus_handle().tab_index(0).tab_stop(true);
        cx.on_focus(&tree_focus, window, Self::tab_into_tree).detach();
        Self { shared, listing: Listing::Hulls, pages, reveal: None, tree_focus, cursor: None, _requests: requests }
    }

    fn page(&self) -> &Page {
        &self.pages[self.listing as usize]
    }

    fn page_mut(&mut self) -> &mut Page {
        &mut self.pages[self.listing as usize]
    }

    pub fn show(&mut self, listing: Listing, cx: &mut Context<Self>) {
        self.listing = listing;
        self.shared.session.update(cx, |session, cx| session.clear_preview(cx));
        cx.notify();
    }

    /// Shows what goes in a slot.
    fn show_slot(&mut self, slot: Slot, cx: &mut Context<Self>) {
        let kind = match slot {
            Slot::Implant(_) => Filter::Implants,
            Slot::Booster(_) => Filter::Boosters,
            _ => {
                let filter = match slot {
                    Slot::FighterBay => Some(Filter::Drones),
                    _ => Rack::of(slot).and_then(|(rack, _)| filters::of_rack(rack)),
                };
                let Some(filter) = filter else { return };
                self.show(Listing::Modules, cx);
                self.page_mut().filters.show_only(&[filter, Filter::Hull]);
                return;
            }
        };
        self.show(Listing::Implants, cx);
        let page = self.page_mut();
        page.filters.show_only(&[kind]);
        page.filters.by_slot = true;
        let opened = Opened::Branch(Key::Slot(slot));
        page.open = HashSet::from([opened]);
        self.reveal = Some(opened);
    }

    fn query(&self, cx: &App) -> Query {
        let page = self.page();
        Query {
            text: page.search.read(cx).value().trim().to_lowercase(),
            filters: page.filters.clone(),
            revision: self.shared.session.read(cx).revision(),
        }
    }

    fn nodes(&mut self, cx: &App) -> Rc<Vec<Node>> {
        let query = self.query(cx);
        if let Some((known, nodes)) = &self.page().found
            && *known == query
        {
            return nodes.clone();
        }
        let session = self.shared.session.read(cx);
        let nodes = Rc::new(session.game().map(|game| self.find(game, session, &query)).unwrap_or_default());
        self.page_mut().found = Some((query, nodes.clone()));
        nodes
    }

    fn find(&self, game: &Game, session: &Session, query: &Query) -> Vec<Node> {
        let text = &query.text;
        let named = |one: i32| {
            text.is_empty() || game.type_name(one).is_some_and(|name| name.to_lowercase().contains(text.as_str()))
        };
        let filters = &query.filters;
        let current = session.simulation();
        match self.listing {
            Listing::Hulls => {
                let hull = current.map(|current| current.fit().ship.type_id);
                let only = hull.filter(|_| filters.has(Filter::CurrentHull));
                game.hulls(&|one| {
                    let fits = || !fits_of(session, one, text).is_empty();
                    only.is_none_or(|only| only == one)
                        && (!filters.has(Filter::Saved) || only.is_some() || fits())
                        && (named(one) || fits())
                })
            }
            Listing::Modules => {
                let keep = |one: i32| {
                    named(one)
                        && filters.takes(|| game.placement(one))
                        && (!filters.has(Filter::Hull) || current.is_none_or(|current| current.can_fit(one)))
                };
                if text.is_empty() {
                    game.market_tree(Tab::Modules, &keep)
                } else {
                    game.market_search(Tab::Modules, &keep)
                }
            }
            Listing::Charges => match self.picked_module(session) {
                Some(module) => game.charge_list(module, &named),
                None if text.is_empty() => game.market_tree(Tab::Charges, &named),
                None => game.market_search(Tab::Charges, &named),
            },
            Listing::Implants => {
                let keep = |one: i32| named(one) && filters.takes(|| game.placement(one));
                if filters.by_slot {
                    let mut slots = game.implant_slots(&keep);
                    match slots.as_mut_slice() {
                        // A lone slot that a search found only shows what is in it.
                        [Node::Branch(only)] if !text.is_empty() => std::mem::take(&mut only.nodes),
                        _ => slots,
                    }
                } else if text.is_empty() {
                    game.market_tree(Tab::Implants, &keep)
                } else {
                    game.market_search(Tab::Implants, &keep)
                }
            }
        }
    }

    /// The module of which only the charges are shown, while it is fitted.
    fn picked_module(&self, session: &Session) -> Option<i32> {
        let picked = self.pages[Listing::Charges as usize].filters.module?;
        session.simulation()?.charged_modules().contains(&picked).then_some(picked)
    }

    fn tabs(&self, cx: &Context<Self>) -> impl IntoElement + use<> {
        let tabs = LISTINGS.iter().enumerate().map(|(index, &(listing, label, _))| {
            let colour = if listing == self.listing { theme::TAB_ACTIVE } else { theme::TAB };
            let background = canvas(
                |_, _, _| (),
                move |bounds, (), window, _| {
                    let cut = window.rem_size() * 6.0;
                    let (left, right) = (bounds.left(), bounds.right());
                    let (top, bottom) = (bounds.top(), bounds.bottom());
                    let mut corners = vec![point(left, top), point(right, top)];
                    if index == LISTINGS.len() - 1 {
                        corners.extend([point(right, bottom - cut), point(right - cut, bottom)]);
                    } else {
                        corners.push(point(right, bottom));
                    }
                    if index == 0 {
                        corners.extend([point(left + cut, bottom), point(left, bottom - cut)]);
                    } else {
                        corners.push(point(left, bottom));
                    }
                    fill(&corners, rgb(colour), window);
                },
            );
            div()
                .id(label)
                .reach()
                .relative()
                .flex_1()
                .h(u(24.0))
                .flex()
                .items_center()
                .justify_center()
                .on_click(cx.listener(move |this, _, _, cx| this.show(listing, cx)))
                .child(background.absolute().left_0().top_0().size_full())
                .child(div().relative().child(label))
        });
        div().flex_none().flex().gap(u(4.0)).children(tabs)
    }

    fn search(&self, cx: &Context<Self>) -> impl IntoElement + use<> {
        let side_button = |id: &'static str, label: &'static str, name: &'static str| {
            let button = div()
                .id(id)
                .reach()
                .w(u(28.0))
                .h(u(32.0))
                .flex()
                .items_center()
                .justify_center()
                .child(div().opacity(0.8).child(texture(name, 14.0)));
            (button, label)
        };
        let collapse = side_button("collapse", "Collapse All Groups", "eveicon/system_icons/collapse_16px");
        let collapsing = cx.listener(|this, _, _, cx| {
            this.page_mut().open.clear();
            cx.notify();
        });
        let views = [
            side_button("by-market-group", "By Market Group", "eveicon/system_icons/folder_16px"),
            side_button("by-slot", "By Slot", "eveicon/system_icons/number_16px"),
        ];
        let by_slot = self.page().filters.by_slot;
        let views = views.into_iter().enumerate().map(|(index, (button, label))| {
            let is_slot = index == 1;
            let button = button.when(by_slot == is_slot, |button| button.bg(rgb(theme::TAB_ACTIVE))).on_click(
                cx.listener(move |this, _, _, cx| {
                    let page = this.page_mut();
                    page.filters.by_slot = is_slot;
                    page.open.clear();
                    cx.notify();
                }),
            );
            tip(label, label, button)
        });
        let magnifier = div().opacity(0.7).child(texture("eveicon/system_icons/search_16px", 16.0));
        div()
            .flex_none()
            .flex()
            .items_center()
            .h(u(32.0))
            .mt(u(8.0))
            .child(tip(collapse.1, collapse.1, collapse.0.on_click(collapsing)))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .h_full()
                    .flex()
                    .items_center()
                    .gap(u(5.0))
                    .pl(u(12.0))
                    .bg(rgb(theme::INPUT))
                    .border_1()
                    .border_color(rgb(theme::INPUT_BORDER))
                    .child(magnifier)
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .capture_action(cx.listener(Self::enter_tree))
                            .child(Input::new(&self.page().search)),
                    ),
            )
            .when(self.listing == Listing::Implants, |row| row.child(div().ml(u(4.0)).flex().children(views)))
    }

    fn tree(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let nodes = self.nodes(cx);
        let text = self.query(cx).text;
        let session = self.shared.session.read(cx);
        if nodes.is_empty() && session.game().is_some() {
            let empty = LISTINGS[self.listing as usize].2;
            let line = div().mt(u(24.0)).w_full().text_center().text_size(u(20.0)).text_color(rgb(theme::MUTED));
            return line.child(empty).into_any_element();
        }
        let count = |hull: i32| fits_of(session, hull, &text).len();
        let leaves = if self.listing == Listing::Hulls { Leaves::Hulls(&count) } else { Leaves::Types };
        let page = self.page();
        let rows = tree::rows(&nodes, &page.open, &leaves);

        let unit = f32::from(window.rem_size());
        if let Some(reveal) = self.reveal.take() {
            let is_it = |row: &Row| matches!(row.kind, Kind::Branch(branch) if Opened::Branch(branch.key) == reveal);
            if let Some(index) = rows.iter().position(is_it) {
                let top: f32 = rows[..index].iter().map(|row| row.height).sum();
                let total: f32 = rows.iter().map(|row| row.height).sum();
                let most = (total - f32::from(self.page().scroll.bounds().size.height) / unit).max(0.0);
                self.page().scroll.set_offset(point(px(0.0), px(-top.min(most) * unit)));
            }
        }
        let scroll = self.page().scroll.clone();
        // No less than the list shows, also before it is drawn and while the window grows.
        let height = f32::from(window.viewport_size().height) / unit;
        let (range, above, below) = tree::visible(&rows, -f32::from(scroll.offset().y) / unit, height);
        let marked = self.cursor.filter(|cursor| cursor.marked && self.tree_focus.is_focused(window));
        let drawn: Vec<_> = range
            .map(|index| {
                let marked = marked.filter(|cursor| cursor.index == index).map(|cursor| cursor.button);
                self.row(&rows[index], index, marked, &text, cx)
            })
            .collect();
        let list = div()
            .id(("tree", self.listing as usize))
            .size_full()
            .overflow_y_scroll()
            .track_scroll(&scroll)
            .child(div().h(u(above)))
            .children(drawn)
            .child(div().h(u(below)));
        let bar = scrollbar(&scroll, unit);
        div()
            .relative()
            .size_full()
            .track_focus(&self.tree_focus)
            .on_key_down(cx.listener(Self::key))
            .on_action(cx.listener(|this, _: &FocusNext, window, cx| this.tab_through(false, window, cx)))
            .on_action(cx.listener(|this, _: &FocusPrevious, window, cx| this.tab_through(true, window, cx)))
            // Before that of a row, so a click next to the rows leaves none of them focused.
            .capture_any_mouse_down(cx.listener(|this, _, _, cx| {
                this.cursor = None;
                cx.notify();
            }))
            .child(list)
            .child(bar)
            .into_any_element()
    }

    /// With `marked` while the keys are on it, which says whether they are on its button.
    fn row(&self, row: &Row, index: usize, marked: Option<bool>, text: &str, cx: &Context<Self>) -> AnyElement {
        let content = match row.kind {
            Kind::Branch(branch) => self.branch_row(branch, row, cx),
            Kind::Hull(hull, fits) => self.hull_row((hull, fits), row, marked == Some(true), cx),
            Kind::Fit(hull, index) => {
                let session = self.shared.session.read(cx);
                match fits_of(session, hull, text).get(index) {
                    Some(&fit) => self.fit_row(fit, (hull, index), cx),
                    None => div().id("gone"),
                }
            }
            Kind::NoItem => leaf().id(("no-item", index)).child("No Item"),
            Kind::Type(type_id) => self.type_row(type_id, cx),
        };
        div()
            .flex_none()
            .h(u(row.height))
            .pl(u(16.0 * row.depth as f32))
            .on_any_mouse_down(cx.listener(move |this, _, _, cx| {
                this.cursor = Some(Cursor { index, button: false, marked: false });
                cx.notify();
            }))
            .child(content.when(marked == Some(false), |row| row.bg(rgb(theme::TREE_HOVER))))
            .into_any_element()
    }

    fn toggle(&self, opened: Opened, cx: &Context<Self>) -> impl Fn(&ClickEvent, &mut Window, &mut App) + 'static {
        cx.listener(move |this, _, _, cx| {
            let open = &mut this.page_mut().open;
            if !open.remove(&opened) {
                open.insert(opened);
            }
            cx.notify();
        })
    }

    fn branch_row(&self, branch: &fitting::Branch, row: &Row, cx: &Context<Self>) -> Stateful<Div> {
        let source = branch.icon.map(|icon| match icon {
            Icon::MarketGroup(id) => Source::MarketGroup(id),
            Icon::MetaGroup(id) => Source::MetaGroup(id),
            Icon::Faction(id) => Source::Faction(id),
        });
        div()
            .id(SharedString::from(format!("{:?}", branch.key)))
            .size_full()
            .flex()
            .items_center()
            .gap(u(5.0))
            .pl(u(8.0))
            .pr(u(6.0))
            .when(row.depth == 0, |head| head.bg(rgb(theme::TREE_HEADER)))
            .hover(|style| style.bg(rgb(theme::TREE_HOVER)))
            .on_click(self.toggle(Opened::Branch(branch.key), cx))
            .child(chevron(row.open))
            .children(source.map(|source| icon(source, 16.0, Paint::Plain)))
            .child(div().flex_1().min_w_0().truncate().child(SharedString::from(branch.label.clone())))
    }

    /// Opens a fit in the tab that is shown, or in a new one when told `true`.
    fn opens(&self, fit: Fit) -> impl Fn(bool, &mut App) + Clone + 'static {
        let session = self.shared.session.clone();
        move |apart, cx| {
            let fit = fit.clone();
            session
                .update(cx, |session, cx| if apart { session.open_in_new_tab(fit, cx) } else { session.open(fit, cx) });
        }
    }

    fn hull_row(&self, (hull, fits): (i32, usize), row: &Row, on_button: bool, cx: &Context<Self>) -> Stateful<Div> {
        let session = self.shared.session.read(cx);
        let name = session.game().and_then(|game| game.type_name(hull)).unwrap_or("Unknown").to_owned();
        let saved = session.saved().fits().iter().filter(|fit| fit.ship.type_id == hull).count();
        let simulate = self.opens(fitting::empty_fit(hull));
        let place = Place::default();
        let menu = {
            let (place, overlays, simulate) = (place.clone(), self.shared.overlays.clone(), simulate.clone());
            let session = self.shared.session.clone();
            move |event: &MouseDownEvent, _: &mut Window, cx: &mut App| {
                let simulate = simulate.clone();
                let entries = vec![
                    info::entry("Show Info", &session, (hull, Subject::Type), place.get(), Side::Right),
                    Entry::Separator,
                    Entry::new("Simulate Ship", move |_, cx| simulate(false, cx)),
                ];
                overlays.update(cx, |overlays, cx| overlays.open_menu(event.position, entries, cx));
            }
        };
        const COUNTS: [&str; 5] = [
            "windowicons/browser",
            "windowicons/member",
            "windowicons/corporation",
            "classes/fitting/iconcommunityfitssmall",
            "classes/fitting/iconalliancesmall",
        ];
        let counts = (fits > 0).then(|| {
            let counts = COUNTS.into_iter().enumerate().map(|(index, name)| {
                let count = if index == 0 { saved } else { 0 };
                let sign = div().flex().items_center().gap(u(3.0)).min_w(u(39.0));
                sign.child(texture(name, 12.0)).child(count.to_string())
            });
            div().flex().line_height(relative(1.2)).children(counts)
        });
        let (apart, toggle) = (simulate.clone(), self.toggle(Opened::Hull(hull), cx));
        let middle = in_new_tab(simulate.clone());
        let button = div()
            .id("simulate")
            .opacity(0.9)
            .when(on_button, |button| outline(button).opacity(1.0))
            .hover(|style| style.opacity(1.0))
            .on_click(move |event, _, cx| {
                cx.stop_propagation();
                simulate(event.modifiers().secondary(cx), cx);
            })
            .child(texture("classes/fitting/iconsimulatortoggle", 22.0));
        div()
            .id(("hull", hull as usize))
            .child(measure(&place))
            .size_full()
            .flex()
            .items_center()
            .gap(u(5.0))
            .pl(u(8.0))
            .pr(u(6.0))
            .hover(|style| style.bg(rgb(theme::TREE_HOVER)))
            .on_click(move |event, window, cx| {
                if event.modifiers().secondary(cx) {
                    apart(true, cx);
                } else {
                    toggle(event, window, cx);
                }
            })
            .on_aux_click(middle)
            .on_mouse_down(MouseButton::Right, menu)
            .on_drag(Dragged::Hull(hull), Dragged::image)
            .child(chevron(row.open))
            .child(tip_with(
                ("hull-tip", hull as usize),
                bonuses::content(&self.shared.session, hull),
                type_icon(hull, 32.0),
            ))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .child(div().truncate().line_height(relative(1.25)).font_weight(FontWeight::SEMIBOLD).child(name))
                    .children(counts),
            )
            .child(tip(("simulate-tip", hull as usize), "Simulate Ship", button))
    }

    fn fit_row(&self, fit: &Fit, (hull, index): (i32, usize), cx: &Context<Self>) -> Stateful<Div> {
        let game = self.shared.session.read(cx).game();
        let ship = || game.and_then(|game| game.type_name(hull)).unwrap_or("Unknown").to_owned();
        let name = fit.name.clone().filter(|name| !name.is_empty()).unwrap_or_else(ship);
        let open = self.opens(fit.clone());
        let middle = in_new_tab(open.clone());
        let menu = {
            let (shared, open, fit) = (self.shared.clone(), open.clone(), fit.clone());
            move |event: &MouseDownEvent, _: &mut Window, cx: &mut App| {
                let open = open.clone();
                let (to, deleted) = (shared.clone(), fit.clone());
                let mut entries = vec![Entry::new("Simulate Fitting", move |_, cx| open(false, cx)), Entry::Separator];
                entries.extend(save::copy_entries(&shared, &fit));
                entries.push(Entry::Separator);
                entries.push(Entry::new("Delete Fitting", move |_, cx| save::delete(&to, deleted.clone(), cx)));
                shared.overlays.update(cx, |overlays, cx| overlays.open_menu(event.position, entries, cx));
            }
        };
        let key = (hull as usize) << 16 | index;
        let tile = div()
            .size(u(16.0))
            .flex()
            .items_center()
            .justify_center()
            .overflow_hidden()
            .bg(rgb(theme::BACKGROUND))
            .border_1()
            .border_color(theme::alpha(0xffffff, 0.25))
            .child(texture("windowicons/browser", 16.0));
        // Everything can be flown with all skills at V, the only character there is yet.
        let flyable = icon(Source::Ui("eveicon/system_icons/checkmark_16px"), 12.0, Paint::Tint(theme::FLYABLE));
        leaf()
            .id(("fit", key))
            .on_click(move |event, _, cx| open(event.modifiers().secondary(cx), cx))
            .on_aux_click(middle)
            .on_mouse_down(MouseButton::Right, menu)
            .child(tip(("fit-tip", key), "This computer", tile))
            .child(div().flex_1().min_w_0().truncate().child(SharedString::from(name)))
            .child(tip(("flyable", key), "Can fly", flyable))
    }

    fn type_row(&self, type_id: i32, cx: &Context<Self>) -> Stateful<Div> {
        let session = self.shared.session.read(cx);
        let name = session.game().and_then(|game| game.type_name(type_id)).unwrap_or("Unknown").to_owned();
        let has_fit = session.simulation().is_some();
        let can_mutate = session.game().is_some_and(|game| game.can_mutate(type_id));
        let key = type_id as usize;
        let (hover, fit) = (self.shared.session.clone(), self.shared.session.clone());
        let place = Place::default();
        let menu = {
            let (place, shared) = (place.clone(), self.shared.clone());
            move |event: &MouseDownEvent, _: &mut Window, cx: &mut App| {
                let at = place.get();
                let mut entries =
                    vec![info::entry("Show Info", &shared.session, (type_id, Subject::Type), at, Side::Right)];
                if has_fit {
                    let session = shared.session.clone();
                    let fit = move |_: &mut Window, cx: &mut App| {
                        session.update(cx, |session, cx| session.fit_type(type_id, None, cx));
                    };
                    entries.extend([Entry::Separator, Entry::new("Fit to Ship", fit)]);
                    if can_mutate {
                        let session = shared.session.clone();
                        entries.push(Entry::new("Fit Mutated", move |_, cx| {
                            session.update(cx, |session, cx| session.fit_mutated(type_id, at, cx));
                        }));
                    }
                }
                shared.overlays.update(cx, |overlays, cx| overlays.open_menu(event.position, entries, cx));
            }
        };
        let with_icon = self.listing == Listing::Charges && self.picked_module(session).is_some();
        let session = self.shared.session.clone();
        let info_place = Place::default();
        let info = div()
            .id("info")
            .child(measure(&info_place))
            .opacity(0.6)
            .hover(|style| style.opacity(1.0))
            .on_click(move |_, _, cx| {
                cx.stop_propagation();
                info::show(&session, (type_id, Subject::Type), info_place.get(), Side::Right, cx);
            })
            .child(texture(info::ICON, 16.0));
        leaf()
            .id(("type", key))
            .child(measure(&place))
            .on_hover(move |over, _, cx| hover.update(cx, |session, cx| session.hover_type(type_id, *over, cx)))
            .on_click(move |event, _, cx| {
                if event.click_count() == 2 {
                    fit.update(cx, |session, cx| session.fit_type(type_id, None, cx));
                }
            })
            .on_mouse_down(MouseButton::Right, menu)
            .when(has_fit, |row| row.on_drag(Dragged::Type(type_id), Dragged::image))
            .children(with_icon.then(|| type_icon(type_id, 20.0)))
            .child(div().flex_1().min_w_0().truncate().child(name))
            .child(tip(("info", key), "Show Info", info))
    }
}

/// What a middle click does.
fn in_new_tab(open: impl Fn(bool, &mut App) + 'static) -> impl Fn(&ClickEvent, &mut Window, &mut App) + 'static {
    move |event, _, cx| {
        if event.is_middle_click() {
            open(true, cx);
        }
    }
}

/// The saved fits of a hull by name; all of them when the search is for the hull itself.
fn fits_of<'a>(session: &'a Session, hull: i32, text: &str) -> Vec<&'a Fit> {
    let has = |name: Option<&str>| name.unwrap_or_default().to_lowercase().contains(text);
    let all = has(session.game().and_then(|game| game.type_name(hull)));
    let of_hull = session.saved().fits().iter().filter(|fit| fit.ship.type_id == hull);
    let mut fits: Vec<&Fit> = of_hull.filter(|fit| all || has(fit.name.as_deref())).collect();
    fits.sort_by_cached_key(|fit| fit.name.as_deref().unwrap_or_default().to_lowercase());
    fits
}

fn leaf() -> gpui::Div {
    div()
        .size_full()
        .flex()
        .items_center()
        .gap(u(5.0))
        .pl(u(21.0))
        .pr(u(6.0))
        .hover(|style| style.bg(rgb(theme::TREE_HOVER)))
}

fn chevron(open: bool) -> impl IntoElement {
    canvas(
        |_, _, _| (),
        move |bounds, (), window, _| {
            let side = bounds.size.width;
            let at = |x: f32, y: f32| {
                bounds.origin + if open { point(side * (1.0 - y), side * x) } else { point(side * x, side * y) }
            };
            fill(&[at(0.25, 0.125), at(0.79, 0.5), at(0.25, 0.875)], rgb(theme::MUTED), window);
        },
    )
    .flex_none()
    .size(u(8.0))
}

impl Render for Browser {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let tree = self.tree(window, cx);
        div()
            .size_full()
            .flex()
            .flex_col()
            .child(self.tabs(cx))
            .child(self.search(cx))
            .child(self.filters(cx))
            .child(div().flex_1().min_h_0().mt(u(8.0)).child(tree))
            .child(self.actions(cx))
    }
}
