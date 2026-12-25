use std::collections::HashSet;
use std::sync::Arc;

use assets::Assets;
use fitting::Simulation;
use fitting::format::{Rounding, clock, duration, hitpoints, number};
use gpui::{
    AnyElement, Context, Div, Entity, IntoElement, PathBuilder, Window, canvas, div, img, point, prelude::*, px,
    relative, rgb,
};

use crate::{session::Session, theme};

pub const WIDTH: f32 = 280.0;

const DAMAGE_TYPES: [&str; 4] = ["em", "thermal", "kinetic", "explosive"];

/// The panel with what EVE says about the fit.
pub struct Statistics {
    session: Entity<Session>,
    assets: Arc<Assets>,
    closed: HashSet<&'static str>,
}

/// One icon with its value.
struct Stat {
    icon: &'static str,
    value: String,
}

struct Section {
    title: &'static str,
    summary: AnyElement,
    content: AnyElement,
}

/// Reads and formats attributes; one that a fit lacks counts as 0.
struct Values<'a>(&'a Simulation);

impl Values<'_> {
    fn ship(&self, name: &str) -> f64 {
        self.0.ship(name).unwrap_or(0.0)
    }

    fn nearest(&self, name: &str, decimals: usize, unit: &str) -> String {
        number(self.ship(name), decimals, Rounding::Nearest) + unit
    }

    fn down(&self, name: &str, unit: &str) -> String {
        number(self.ship(name), 0, Rounding::Down) + unit
    }
}

impl Statistics {
    pub fn new(session: Entity<Session>, assets: Arc<Assets>, cx: &mut Context<Self>) -> Self {
        cx.observe(&session, |_, _, cx| cx.notify()).detach();
        Self { session, assets, closed: HashSet::new() }
    }

    fn icon(&self, texture: &str, size: f32) -> Div {
        let path = self.assets.images.ui_texture(texture);
        div().flex_none().size(px(size)).children(path.map(|path| img(path).size_full()))
    }

    fn stat(&self, stat: Stat) -> Div {
        div()
            .flex()
            .items_center()
            .gap(px(3.0))
            .min_h(px(25.0))
            .child(self.icon(&format!("classes/fitting/statsicons/{}", stat.icon), 20.0))
            .child(stat.value)
    }

    fn grid<const N: usize>(&self, stats: [Stat; N]) -> AnyElement {
        div().grid().grid_cols(2).children(stats.map(|stat| self.stat(stat))).into_any_element()
    }

    fn capacitor(&self, values: &Values) -> Section {
        // Negative while the capacitor is stable.
        let depletes_in = values.0.ship("capacitorDepletesIn").unwrap_or(-1.0);
        let stable = depletes_in < 0.0;
        let level = if stable { values.ship("capacitorStablePercentage") / 100.0 } else { 0.0 };
        let recharge = duration(values.ship("rechargeRate") / 1000.0, Rounding::Down);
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
                .gap(px(10.0))
                .pl(px(5.0))
                .child(capacitor_ring(values.ship("capacitorCapacity"), level as f32))
                .child(
                    div()
                        .child(format!(
                            "{} GJ / {recharge}",
                            number(values.ship("capacitorCapacity"), 1, Rounding::Down)
                        ))
                        .child(format!(
                            "Δ {} ({})",
                            values.nearest("capacitorPeakDelta", 1, " GJ/s"),
                            values.nearest("capacitorPeakDeltaPercentage", 1, "%")
                        )),
                )
                .into_any_element(),
        }
    }

    fn offense(&self, values: &Values) -> Section {
        let dps = values.nearest("damagePerSecondWithoutReload", 1, " dps");
        let with_reload = values.nearest("damagePerSecondWithReload", 1, " dps");
        let both = if dps == with_reload { dps.clone() } else { format!("{dps} ({with_reload})") };
        // The first is too long to share its row.
        let content = div()
            .child(self.stat(Stat { icon: "turretdps", value: both }))
            .child(self.stat(Stat { icon: "alphastrike", value: values.nearest("damageAlpha", 0, " HP") }));
        Section { title: "Offense", summary: dps.into_any_element(), content: content.into_any_element() }
    }

    fn defense(&self, values: &Values) -> Section {
        let recharge = values.0.ship("passiveShieldRechargeRate").unwrap_or(0.0);
        let recharge =
            if recharge > 0.0 { number(recharge, 0, Rounding::Down) + " hp/s" } else { "No Module".to_owned() };
        let row = || div().flex().items_center().gap(px(6.0)).h(px(32.0)).pr(px(10.0));
        let layer = |stat: Stat, prefix: &str| {
            row().child(self.stat(stat).flex_1()).children(DAMAGE_TYPES.iter().zip(theme::DAMAGE).map(
                |(damage, colour)| {
                    // The structure's attributes have no prefix, and so start without a capital.
                    let name = if prefix.is_empty() {
                        format!("{damage}DamageResonance")
                    } else {
                        format!("{prefix}{}{}DamageResonance", damage[..1].to_uppercase(), &damage[1..])
                    };
                    resistance_bar(1.0 - values.0.ship(&name).unwrap_or(1.0), colour)
                },
            ))
        };
        let shield = hitpoints(values.ship("shieldCapacity"));
        let shield = if values.0.is_structure() {
            shield
        } else {
            format!("{shield}\n{} s", number(values.ship("shieldRechargeRate") / 1000.0, 0, Rounding::Down))
        };
        let content = div()
            .child(row().child(self.stat(Stat { icon: "passiveshieldrecharge", value: recharge }).flex_1()).children(
                DAMAGE_TYPES.map(|damage| {
                    let icon = self.icon(&format!("classes/fitting/statsicons/{damage}resistance"), 22.0);
                    div().w(px(40.0)).flex().justify_center().child(icon)
                }),
            ))
            .child(layer(Stat { icon: "shieldhp", value: shield }, "shield"))
            .child(layer(Stat { icon: "armorhp", value: hitpoints(values.ship("armorHP")) }, "armor"))
            .child(layer(Stat { icon: "structurehp", value: hitpoints(values.ship("hp")) }, ""));
        Section {
            title: "Defense",
            summary: values.down("ehp", " ehp").into_any_element(),
            content: content.into_any_element(),
        }
    }

    fn targeting(&self, values: &Values) -> Section {
        const SENSORS: [(&str, &str); 4] = [
            ("scanRadarStrength", "sensorstrengthamarr"),
            ("scanGravimetricStrength", "sensorstrengthcaldari"),
            ("scanMagnetometricStrength", "sensorstrengthgallente"),
            ("scanLadarStrength", "sensorstrengthminmatar"),
        ];
        // EVE shows the strongest; the first of a tie.
        let (sensor, icon) = SENSORS
            .into_iter()
            .reduce(|best, one| if values.ship(one.0) > values.ship(best.0) { one } else { best })
            .expect("there are four");
        let targets = number(values.ship("maxTargets"), 0, Rounding::Up) + "x";
        Section {
            title: "Targeting",
            summary: kilometres(values.ship("maxTargetRange")).into_any_element(),
            content: self.grid([
                Stat { icon, value: values.nearest(sensor, 2, " points") },
                Stat { icon: "scanresolution", value: values.down("scanResolution", " mm") },
                Stat { icon: "signatureradius", value: values.nearest("signatureRadius", 0, " m") },
                Stat { icon: "maximumlockedtargets", value: targets },
            ]),
        }
    }

    fn navigation(&self, values: &Values) -> Section {
        let mass = number(values.ship("mass") / 1000.0, 2, Rounding::Nearest) + " t";
        Section {
            title: "Navigation",
            summary: values.nearest("maxVelocity", 1, " m/s").into_any_element(),
            content: self.grid([
                Stat { icon: "mass", value: mass },
                Stat { icon: "inertiamodifier", value: values.nearest("agility", 4, "x") },
                Stat { icon: "warpspeed", value: values.nearest("warpSpeedMultiplier", 2, " AU/s") },
                Stat { icon: "aligntime", value: values.nearest("alignTime", 2, "s") },
            ]),
        }
    }

    fn drones(&self, values: &Values) -> Section {
        let (used, total) = (values.ship("droneBandwidthLoad"), values.ship("droneBandwidth"));
        let short = |value| {
            let text = number(value, 1, Rounding::Nearest);
            text.strip_suffix(".0").map(str::to_owned).unwrap_or(text)
        };
        let range = kilometres(values.0.character("droneControlDistance").unwrap_or(0.0));
        let bandwidth = format!("{}/{} Mbit/sec", short(used), short(total));
        let bandwidth = self.stat(Stat { icon: "bandwidth", value: bandwidth });
        Section {
            title: "Drones",
            summary: values.nearest("droneDamagePerSecond", 1, " dps").into_any_element(),
            content: div()
                .grid()
                .grid_cols(2)
                .child(bandwidth.when(used > total, |stat| stat.text_color(rgb(theme::BAD))))
                .child(self.stat(Stat { icon: "controlrange", value: range }))
                .child(div().pl(px(23.0)).child(values.nearest("droneActive", 0, " Active")))
                .into_any_element(),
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
                    .on_click(toggle)
                    .flex()
                    .items_center()
                    .gap(px(4.0))
                    .h(px(20.0))
                    .pl(px(4.0))
                    .pr(px(14.0))
                    .bg(rgb(theme::STATS_HEADER))
                    .child(caret(open))
                    .child(div().flex_1().child(title))
                    .child(section.summary),
            )
            .when(open, |shown| shown.child(div().pt(px(5.0)).pb(px(6.0)).child(section.content)))
    }
}

impl Render for Statistics {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let session = self.session.read(cx);
        let sections = session.simulation().map(|simulation| {
            let values = Values(simulation);
            let mut sections =
                vec![self.capacitor(&values), self.offense(&values), self.defense(&values), self.targeting(&values)];
            if !simulation.is_structure() {
                sections.extend([self.navigation(&values), self.drones(&values)]);
            }
            sections
        });
        div()
            .id("statistics")
            .w(px(WIDTH))
            .flex_none()
            .h_full()
            .overflow_y_scroll()
            .py(px(4.0))
            .flex()
            .flex_col()
            .gap(px(4.0))
            .line_height(relative(1.25))
            .bg(rgb(theme::SURFACE))
            .children(sections.into_iter().flatten().map(|section| self.section(section, cx)))
    }
}

fn kilometres(metres: f64) -> String {
    number(metres / 1000.0, 2, Rounding::Nearest) + " km"
}

fn resistance_bar(resistance: f64, colour: u32) -> impl IntoElement {
    let text = number(resistance * 100.0, 0, Rounding::Up) + " %";
    div()
        .relative()
        .w(px(40.0))
        .h(px(16.0))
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
            fill(&corners, theme::alpha(theme::MUTED, 1.0), window);
        },
    )
    .size(px(10.0))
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
            for column in 0..columns {
                let (sin, cos) = (column as f32 / columns as f32 * std::f32::consts::TAU).sin_cos();
                let at = |x: f32, y: f32| bounds.center() + point(px(x * cos - y * sin), px(x * sin + y * cos));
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
    .size(px(2.0 * RADIUS))
}

fn fill(corners: &[gpui::Point<gpui::Pixels>], colour: gpui::Rgba, window: &mut Window) {
    let mut path = PathBuilder::fill();
    path.add_polygon(corners, true);
    if let Ok(path) = path.build() {
        window.paint_path(path, colour);
    }
}
