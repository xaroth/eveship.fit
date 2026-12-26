use std::collections::HashSet;

use fitting::format::{Rounding, clock, duration, hitpoints, number};
use fitting::{Simulation, Slot};
use gpui::{
    AnyElement, ClickEvent, Context, Div, Entity, IntoElement, PathBuilder, ScrollHandle, Window, canvas, div, point,
    prelude::*, px, relative, rgb,
};

use super::{
    price::price,
    profiles::{Picker, damage_icons, damage_shares},
};
use crate::{
    damage_profiles::UNIFORM,
    layout::Shared,
    theme,
    ui::{Entry, Reach, action, scrollbar, texture, tip, u},
};

pub const WIDTH: f32 = 280.0;

const DAMAGE_TYPES: [&str; 4] = ["em", "thermal", "kinetic", "explosive"];

/// The ways a ship gets its hitpoints back: the attribute, icon and label of each.
const REPAIRS: [(&str, &str, &str); 4] = [
    ("armorRepairRate", "classes/fitting/statsicons/armorrepairrate", "Armor repair rate"),
    ("hullRepairRate", "classes/fitting/statsicons/hullrepairrate", "Hull repair rate"),
    ("passiveShieldRechargeRate", "classes/fitting/statsicons/passiveshieldrecharge", "Passive shield recharge"),
    ("shieldBoostRate", "classes/fitting/statsicons/shieldboostrate", "Shield boost rate"),
];
/// Which every ship has.
const PASSIVE_RECHARGE: usize = 2;

/// The panel with what EVE says about the fit; all zeros without one.
pub struct Statistics {
    shared: Shared,
    closed: HashSet<&'static str>,
    /// Of `REPAIRS`.
    repair: usize,
    profile: Entity<Picker>,
    scroll: ScrollHandle,
}

struct Section {
    title: &'static str,
    summary: AnyElement,
    content: AnyElement,
}

/// Reads and formats attributes; one that a fit lacks counts as 0.
struct Values<'a> {
    /// The fit, or what it would be with what the pointer is on.
    shown: Option<&'a Simulation>,
    /// The fit itself, while it is not what is shown.
    before: Option<&'a Simulation>,
}

impl Values<'_> {
    fn ship(&self, name: &str) -> f64 {
        read(self.shown, name)
    }

    /// The text of an attribute, coloured when what the pointer is on makes it better or worse.
    fn text(&self, name: &str, format: impl Fn(f64) -> String) -> Div {
        self.changed(name, format, read)
    }

    fn character(&self, name: &str, format: impl Fn(f64) -> String) -> Div {
        self.changed(name, format, |simulation, name| {
            simulation.and_then(|simulation| simulation.character(name)).unwrap_or(0.0)
        })
    }

    fn changed(
        &self,
        name: &str,
        format: impl Fn(f64) -> String,
        read: impl Fn(Option<&Simulation>, &str) -> f64,
    ) -> Div {
        let value = read(self.shown, name);
        let text = div().flex_none().child(format(value));
        let Some(before) = self.before else { return text };
        let was = read(Some(before), name);
        // Not what is hidden by rounding.
        if format(was) == format(value) {
            return text;
        }
        let better = (value > was) == before.game().high_is_good(name);
        text.text_color(rgb(if better { theme::GOOD } else { theme::BAD }))
    }

    fn nearest(&self, name: &str, decimals: usize, unit: &str) -> Div {
        self.text(name, |value| number(value, decimals, Rounding::Nearest) + unit)
    }

    fn down(&self, name: &str, unit: &str) -> Div {
        self.text(name, |value| number(value, 0, Rounding::Down) + unit)
    }
}

fn read(simulation: Option<&Simulation>, name: &str) -> f64 {
    simulation.and_then(|simulation| simulation.ship(name)).unwrap_or(0.0)
}

/// An icon with what it is about.
fn stat(icon: &'static str, label: &'static str, value: impl IntoElement) -> Div {
    div().flex().child(tip(
        label,
        label,
        div().flex().items_center().gap(u(3.0)).min_h(u(25.0)).child(texture(icon, 20.0)).child(value),
    ))
}

fn grid<const N: usize>(stats: [Div; N]) -> AnyElement {
    div().grid().grid_cols(2).children(stats).into_any_element()
}

impl Statistics {
    pub fn new(shared: Shared, cx: &mut Context<Self>) -> Self {
        cx.observe(&shared.session, |_, _, cx| cx.notify()).detach();
        cx.observe(&shared.prices, |_, _, cx| cx.notify()).detach();
        let profile = cx.new(|_| Picker::new(shared.clone()));
        Self { shared, closed: HashSet::new(), repair: PASSIVE_RECHARGE, profile, scroll: ScrollHandle::new() }
    }

    fn capacitor(&self, values: &Values) -> Section {
        // Negative while the capacitor is stable.
        let depletes_in = values.shown.and_then(|shown| shown.ship("capacitorDepletesIn")).unwrap_or(-1.0);
        let stable = depletes_in < 0.0;
        let level = if stable { values.ship("capacitorStablePercentage") / 100.0 } else { 0.0 };
        let capacity = values.text("capacitorCapacity", |value| {
            // Without a separator for the thousands.
            number(value, 1, Rounding::Down).replace(',', "") + " GJ"
        });
        let recharge = values.text("rechargeRate", |value| duration(value / 1000.0, Rounding::Down));
        let line = || div().flex().items_center().min_h(u(25.0)).whitespace_nowrap();
        Section {
            title: "Capacitor",
            summary: if stable {
                div().text_color(rgb(theme::GOOD)).child("Stable")
            } else {
                div().text_color(rgb(theme::BAD)).child(format!("Depletes in {}", clock(depletes_in, Rounding::Down)))
            }
            .into_any_element(),
            content: div()
                .flex()
                .items_center()
                .gap(u(10.0))
                .pl(u(5.0))
                .child(capacitor_ring(values.ship("capacitorCapacity"), level as f32))
                .child(
                    div()
                        .child(line().child(tip(
                            "capacity",
                            "Capacity / Recharge Time",
                            div().flex().child(capacity).child(" / ").child(recharge),
                        )))
                        .child(
                            line().child(tip(
                                "delta",
                                "Peak Recharge Minus Usage",
                                div()
                                    .flex()
                                    .child("Δ ")
                                    .child(values.nearest("capacitorPeakDelta", 1, " GJ/s"))
                                    .child(" (")
                                    .child(values.nearest("capacitorPeakDeltaPercentage", 1, "%"))
                                    .child(")"),
                            )),
                        ),
                )
                .into_any_element(),
        }
    }

    fn offense(&self, values: &Values) -> Section {
        let dps = |name| values.nearest(name, 1, " dps");
        let text = |name| number(values.ship(name), 1, Rounding::Nearest);
        let same = text("damagePerSecondWithoutReload") == text("damagePerSecondWithReload");
        let both = div()
            .flex()
            .whitespace_nowrap()
            .child(dps("damagePerSecondWithoutReload"))
            .when(!same, |both| both.child(" (").child(dps("damagePerSecondWithReload")).child(")"));
        let content = div()
            .flex()
            .child(stat("classes/fitting/statsicons/turretdps", "Damage per Second (with Reload)", both))
            .child(stat(
                "classes/fitting/statsicons/alphastrike",
                "Alpha Strike",
                values.nearest("damageAlpha", 0, " HP"),
            ));
        Section {
            title: "Offense",
            summary: dps("damagePerSecondWithoutReload").into_any_element(),
            content: content.into_any_element(),
        }
    }

    fn defense(&self, values: &Values, cx: &Context<Self>) -> Section {
        let (attribute, icon, label) = REPAIRS[self.repair];
        let recharge = values.text(attribute, |value| match number(value, 0, Rounding::Down) {
            _ if value <= 0.0 => "No Module".to_owned(),
            rate => rate + " hp/s",
        });
        let picker = div()
            .id("repair")
            .reach()
            .relative()
            .on_click(cx.listener(|this, event: &ClickEvent, _, cx| this.pick_repair(event, cx)))
            .child(div().absolute().left_0().top(u(-4.0)).child(texture("shared/triangleup", 8.0)))
            .child(stat(icon, label, recharge));
        // Clear of the scrollbar.
        let row = || div().flex().items_center().gap(u(6.0)).h(u(32.0)).pr(u(10.0));
        let layer = |stat: Div, prefix: &str| {
            row().child(stat.flex_1().min_w_0()).children(DAMAGE_TYPES.iter().zip(theme::DAMAGE).map(
                |(damage, colour)| {
                    // The structure's attributes have no prefix, and so start without a capital.
                    let name = if prefix.is_empty() {
                        format!("{damage}DamageResonance")
                    } else {
                        format!("{prefix}{}{}DamageResonance", damage[..1].to_uppercase(), &damage[1..])
                    };
                    resistance_bar(values, &name, colour)
                },
            ))
        };
        let shield = values.text("shieldCapacity", hitpoints);
        let is_structure = values.shown.is_some_and(Simulation::is_structure);
        let shield = div().line_height(relative(1.35)).child(shield).when(!is_structure, |lines| {
            lines.child(values.text("shieldRechargeRate", |value| number(value / 1000.0, 0, Rounding::Down) + " s"))
        });
        let current = self.shared.session.read(cx).profiles().current().map_or(UNIFORM, |one| one.profile);
        let icons =
            row().h(u(26.0)).child(div().flex_1().min_w_0().flex().child(picker)).children(damage_icons(&current));
        let shares = row().h(u(4.0)).items_start().child(div().flex_1()).children(damage_shares(&current));
        let content = div()
            .child(icons)
            .child(shares)
            .child(layer(
                stat("classes/fitting/statsicons/shieldhp", "Shield Hitpoints / Recharge Time", shield),
                "shield",
            ))
            .child(layer(
                stat("classes/fitting/statsicons/armorhp", "Armor Hitpoints", values.text("armorHP", hitpoints)),
                "armor",
            ))
            .child(layer(
                stat("classes/fitting/statsicons/structurehp", "Structure Hitpoints", values.text("hp", hitpoints)),
                "",
            ));
        Section {
            title: "Defense",
            summary: div()
                .flex()
                .gap(u(8.0))
                .child(self.profile.clone())
                .child(values.down("ehp", " ehp"))
                .into_any_element(),
            content: content.into_any_element(),
        }
    }

    fn pick_repair(&mut self, event: &ClickEvent, cx: &mut Context<Self>) {
        let entries = REPAIRS.iter().enumerate().map(|(index, &(_, icon, label))| {
            let this = cx.entity();
            Entry::new(label, move |_, cx| {
                this.update(cx, |this, cx| {
                    this.repair = index;
                    cx.notify();
                });
            })
            .icon(icon)
        });
        let entries = entries.collect();
        self.shared.overlays.update(cx, |overlays, cx| overlays.open_menu(event.position(), entries, cx));
    }

    fn targeting(&self, values: &Values) -> Section {
        const SENSORS: [(&str, &str); 4] = [
            ("scanRadarStrength", "classes/fitting/statsicons/sensorstrengthamarr"),
            ("scanGravimetricStrength", "classes/fitting/statsicons/sensorstrengthcaldari"),
            ("scanMagnetometricStrength", "classes/fitting/statsicons/sensorstrengthgallente"),
            ("scanLadarStrength", "classes/fitting/statsicons/sensorstrengthminmatar"),
        ];
        // EVE shows the strongest; the first of a tie.
        let (sensor, icon) = SENSORS
            .into_iter()
            .reduce(|best, one| if values.ship(one.0) > values.ship(best.0) { one } else { best })
            .expect("there are four");
        let targets = values.text("maxTargets", |value| number(value, 0, Rounding::Up) + "x");
        Section {
            title: "Targeting",
            summary: values.text("maxTargetRange", kilometres).into_any_element(),
            content: grid([
                stat(icon, "Sensor Strength", values.nearest(sensor, 2, " points")),
                stat(
                    "classes/fitting/statsicons/scanresolution",
                    "Scan Resolution",
                    values.down("scanResolution", " mm"),
                ),
                stat(
                    "classes/fitting/statsicons/signatureradius",
                    "Signature Radius",
                    values.nearest("signatureRadius", 0, " m"),
                ),
                stat("classes/fitting/statsicons/maximumlockedtargets", "Maximum Locked Targets", targets),
            ]),
        }
    }

    fn navigation(&self, values: &Values) -> Section {
        let mass = values.text("mass", |value| number(value / 1000.0, 2, Rounding::Nearest) + " t");
        Section {
            title: "Navigation",
            summary: values.nearest("maxVelocity", 1, " m/s").into_any_element(),
            content: grid([
                stat("classes/fitting/statsicons/mass", "Mass", mass),
                stat(
                    "classes/fitting/statsicons/inertiamodifier",
                    "Inertia Modifier",
                    values.nearest("agility", 4, "x"),
                ),
                stat(
                    "classes/fitting/statsicons/warpspeed",
                    "Ship Warp Speed",
                    values.nearest("warpSpeedMultiplier", 2, " AU/s"),
                ),
                stat("classes/fitting/statsicons/aligntime", "Align Time", values.nearest("alignTime", 2, "s")),
            ]),
        }
    }

    fn drones(&self, values: &Values) -> Section {
        let (used, total) = (values.ship("droneBandwidthLoad"), values.ship("droneBandwidth"));
        let short = |value| {
            let text = number(value, 1, Rounding::Nearest);
            text.strip_suffix(".0").map(str::to_owned).unwrap_or(text)
        };
        let bandwidth = div()
            .flex()
            .when(used > total, |stat| stat.text_color(rgb(theme::BAD)))
            .child(values.text("droneBandwidthLoad", short))
            .child("/")
            .child(values.text("droneBandwidth", |value| short(value) + " Mbit/sec"));
        Section {
            title: "Drones",
            summary: values.nearest("droneDamagePerSecond", 1, " dps").into_any_element(),
            content: grid([
                stat("classes/fitting/statsicons/bandwidth", "Drone Bandwidth", bandwidth),
                stat(
                    "classes/fitting/statsicons/controlrange",
                    "Drone Control Range",
                    values.character("droneControlDistance", kilometres),
                ),
                div().pl(u(23.0)).min_h(u(25.0)).flex().items_center().child(values.nearest(
                    "droneActive",
                    0,
                    " Active",
                )),
            ]),
        }
    }

    fn fighters(&self, values: &Values, cx: &Context<Self>) -> Section {
        let (mut full, mut partial) = (0, 0);
        if let Some(shown) = values.shown {
            let squadrons = shown.fit().items.iter().filter_map(|item| match item.slot {
                Slot::FighterTube(index) => shown.squadron(index),
                _ => None,
            });
            for squadron in squadrons {
                if squadron.quantity >= squadron.size {
                    full += 1;
                } else {
                    partial += 1;
                }
            }
        }
        let lines = div().child(format!("{full} Full Squadrons")).child(format!("{partial} Partial Squadrons"));
        let manage = action("manage-fighters", "Manage", true).h(u(30.0)).min_w(u(0.0)).on_click(cx.listener(
            |this, _, _, cx| {
                this.shared.session.update(cx, |session, cx| session.manage_fighters(cx));
            },
        ));
        let content =
            div().flex().items_center().justify_between().py(u(4.0)).pl(u(4.0)).pr(u(10.0)).child(lines).child(manage);
        Section { title: "Fighters", summary: div().into_any_element(), content: content.into_any_element() }
    }

    fn fuel(&self, values: &Values) -> Section {
        let per_day = |simulation: &Simulation| simulation.fuel() * 24.0;
        let (now, was) = (values.shown.map_or(0.0, per_day), values.before.map(per_day));
        let usage = div()
            .when_some(was.filter(|&was| was != now), |text, was| {
                text.text_color(rgb(if now < was { theme::GOOD } else { theme::BAD }))
            })
            .child(number(now, 0, Rounding::Nearest) + " units/day");
        Section {
            title: "Fuel",
            summary: div().into_any_element(),
            content: grid([stat("classes/fitting/statsicons/fuel", "Fuel Usage", usage)]),
        }
    }

    fn section(&self, section: Section, cx: &Context<Self>) -> impl IntoElement + use<> {
        let title = section.title;
        let open = !self.closed.contains(title);
        let toggle = cx.listener(move |this, _, _, cx| {
            if !this.closed.remove(title) {
                this.closed.insert(title);
            }
            cx.notify();
        });
        div()
            .child(
                div()
                    .id(title)
                    .reach()
                    .on_click(toggle)
                    .flex()
                    .items_center()
                    .gap(u(4.0))
                    .h(u(20.0))
                    .pl(u(4.0))
                    .pr(u(14.0))
                    .bg(rgb(theme::STATS_HEADER))
                    .child(caret(open))
                    .child(div().flex_1().child(title))
                    .child(section.summary),
            )
            .when(open, |shown| shown.child(div().pt(u(5.0)).pb(u(6.0)).child(section.content)))
    }
}

impl Render for Statistics {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let session = self.shared.session.read(cx);
        let before = session.simulation().filter(|_| session.is_preview());
        let values = Values { shown: session.shown(), before };
        let mut sections =
            vec![self.capacitor(&values), self.offense(&values), self.defense(&values, cx), self.targeting(&values)];
        if values.shown.is_some_and(Simulation::is_structure) {
            sections.extend([self.fighters(&values, cx), self.fuel(&values)]);
        } else {
            let has_fighters = values.shown.is_some_and(|shown| shown.fighter_bay().total > 0.0);
            let last = if has_fighters { self.fighters(&values, cx) } else { self.drones(&values) };
            sections.extend([self.navigation(&values), last]);
        }
        let sections = div()
            .id("statistics")
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .track_scroll(&self.scroll)
            .flex()
            .flex_col()
            .gap(u(4.0))
            .children(sections.into_iter().map(|section| self.section(section, cx)));
        let bar = scrollbar(&self.scroll, f32::from(window.rem_size()));
        let sections = div().relative().flex_1().min_h_0().flex().flex_col().child(sections).child(bar);
        let price = price(self.shared.prices.read(cx).fit(), session.game());
        div().size_full().flex().flex_col().child(sections).child(price)
    }
}

fn kilometres(metres: f64) -> String {
    number(metres / 1000.0, 2, Rounding::Nearest) + " km"
}

fn resistance_bar(values: &Values, resonance: &str, colour: u32) -> impl IntoElement + use<> {
    let read = |simulation: Option<&Simulation>, name: &str| simulation.and_then(|one| one.ship(name)).unwrap_or(1.0);
    let resistance = 1.0 - read(values.shown, resonance);
    let text = values.changed(resonance, |value| number((1.0 - value) * 100.0, 0, Rounding::Up) + " %", read);
    div()
        .relative()
        .flex_none()
        .w(u(40.0))
        .h(u(16.0))
        .flex()
        .items_center()
        .justify_center()
        .bg(rgb(theme::RESISTANCE))
        .child(
            div().absolute().left_0().top_0().h_full().w(relative(resistance.clamp(0.0, 1.0) as f32)).bg(rgb(colour)),
        )
        .child(div().relative().child(text))
}

/// Points down when the section is open, and right when it is not.
fn caret(open: bool) -> impl IntoElement {
    canvas(
        |_, _, _| (),
        move |bounds, (), window, _| {
            let at = |x: f32, y: f32| bounds.origin + point(bounds.size.width * x, bounds.size.height * y);
            let corners = if open {
                [at(0.1, 0.3), at(0.9, 0.3), at(0.5, 0.75)]
            } else {
                [at(0.3, 0.1), at(0.75, 0.5), at(0.3, 0.9)]
            };
            fill(&corners, rgb(theme::TEXT), window);
        },
    )
    .size(u(10.0))
}

/// EVE's ring of capacitor cells, of which it lights as many as the level the capacitor settles at.
fn capacitor_ring(capacity: f64, level: f32) -> impl IntoElement {
    /// How wide the cells of a column are, from the outside in, and how high.
    const CELLS: [f32; 3] = [8.0, 6.0, 4.0];
    const HEIGHT: f32 = 4.0;
    const RADIUS: f32 = 15.0;
    const GAP: f32 = 0.5;

    let columns = (capacity / 50.0).floor().clamp(0.0, 10.0) as usize;
    let lit = (level * (columns * CELLS.len()) as f32).floor() as usize;
    canvas(
        |_, _, _| (),
        move |bounds, (), window, _| {
            let unit = f32::from(window.rem_size());
            for column in 0..columns {
                let (sin, cos) = (column as f32 / columns as f32 * std::f32::consts::TAU).sin_cos();
                let at = |x: f32, y: f32| bounds.center() + point(px(x * cos - y * sin), px(x * sin + y * cos)) * unit;
                for (cell, width) in CELLS.into_iter().enumerate() {
                    // They light up from the inside out, starting left of the top and going counter-clockwise.
                    let order = (columns - 1 - column) * CELLS.len() + (CELLS.len() - 1 - cell);
                    let colour = if order < lit { theme::capacitor_lit(level) } else { theme::capacitor_empty() };
                    let top = -RADIUS + cell as f32 * HEIGHT;
                    let (bottom, half) = (top + HEIGHT - GAP, width / 2.0 - GAP);
                    fill(&[at(-half, top), at(half, top), at(half, bottom), at(-half, bottom)], colour, window);
                }
            }
        },
    )
    .flex_none()
    .size(u(2.0 * RADIUS))
}

pub fn fill(corners: &[gpui::Point<gpui::Pixels>], colour: gpui::Rgba, window: &mut Window) {
    let mut path = PathBuilder::fill();
    path.add_polygon(corners, true);
    if let Ok(path) = path.build() {
        window.paint_path(path, colour);
    }
}
