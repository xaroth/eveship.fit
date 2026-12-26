//! What the wheel is made of. The numbers come from the website, which measured them on the client.

use fitting::{Rack, Simulation, Slot, SlotContent, State, Usage};
use gpui::{point, size};

use super::canvas::{CLEAR, Canvas, Colour, fade, sample, tint};
use super::{Baked, polar};
use crate::{textures::Textures, textures::render_image, theme};

/// Where the slots start; the hull is inside.
pub const INNER_RADIUS: f32 = 208.0;
const OUTER_RADIUS: f32 = 268.0;
/// Of the middle of a slot, and of its icon.
const SLOT_RADIUS: f32 = 238.0;
const ICON_RADIUS: f32 = 239.0;
const SLOT_SIZE: f32 = 60.5;
const AMMO_RADIUS: f32 = 264.5;
/// Of the first action of a slot, and how far each is inward from the one before.
const ACTION_RADIUS: f32 = 205.5;
pub const ACTION_SIZE: f32 = 16.5;
const MODE_RADIUS: f32 = 242.0;
const MODE_ANGLES: [f32; 3] = [-99.0, -109.0, -119.0];
const MODE_SIZE: f32 = 32.0;
/// How large the textures of the wheel as a whole are.
const TEXTURE_SIZE: f32 = 640.0;

const RACKS: [(Rack, u8); 5] =
    [(Rack::High, 8), (Rack::Medium, 8), (Rack::Low, 8), (Rack::Rig, 3), (Rack::Subsystem, 4)];

/// A part of the wheel that is drawn apart. Equal pieces look the same.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Piece {
    Rings,
    Marker(Rack),
    Slot { rack: Rack, index: u8, look: Look, hovered: bool },
    Action { rack: Rack, index: u8, place: u8, sign: Sign, hovered: bool },
    Hardpoints { kind: Hardpoint, used: u8, total: u8 },
    Mode { index: u8, active: bool, hovered: bool },
    Gauge { resource: Resource, permille: u16, over: bool },
    Scales,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Look {
    /// A slot the ship does not have.
    Unavailable,
    Empty,
    /// What the pointer is about to put there.
    Preview {
        icon: i32,
    },
    Fitted {
        icon: i32,
        light: Light,
        activatable: bool,
        /// Whether it is loaded, for a module that takes charges.
        ammo: Option<bool>,
        mutated: bool,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Light {
    Offline,
    Online,
    Active,
    Overload,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Hardpoint {
    Turret,
    Launcher,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Resource {
    Cpu,
    Power,
    Calibration,
}

/// What a button of a slot shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Sign {
    Unfit,
    Info,
    Power,
    /// The module, while the slot shows its charge.
    Module(i32),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Action {
    RemoveCharge,
    ChargeInfo,
    Module,
    Unfit,
    Info,
    Power,
}

/// What the pointer can press.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Target {
    Slot(Slot),
    /// One of the buttons of a slot.
    Action(Slot, Action),
    /// Between a slot and its buttons, which only keeps them there.
    Bridge(Slot),
    Mode(i32),
}

impl Target {
    fn slot(self) -> Option<Slot> {
        match self {
            Self::Slot(slot) | Self::Action(slot, _) | Self::Bridge(slot) => Some(slot),
            Self::Mode(_) => None,
        }
    }
}

/// The wheel while there is no ship in it.
pub fn empty() -> Vec<Piece> {
    vec![Piece::Rings, Piece::Scales]
}

/// The pieces for a fit, from back to front. With `before`, it is what that fit would become.
pub fn of(simulation: &Simulation, before: Option<&Simulation>, hover: Option<Target>) -> Vec<Piece> {
    let mut pieces = vec![Piece::Rings];
    pieces.extend([Rack::High, Rack::Medium, Rack::Low].map(Piece::Marker));
    let mut buttons = Vec::new();
    for (rack, index) in places(simulation) {
        let slot = rack.slot(index);
        let content = simulation.content(slot);
        let is_new = |content: &SlotContent| {
            let kind = |content: SlotContent| (content.type_id, content.charge);
            before.is_some_and(|before| before.content(slot).map(kind) != Some(kind(*content)))
        };
        let look = match content {
            Some(content) if is_new(&content) => Look::Preview { icon: content.charge.unwrap_or(content.type_id) },
            Some(content) => look(&content),
            None if index < simulation.slots(rack) => Look::Empty,
            None => Look::Unavailable,
        };
        let hovered = hover.and_then(Target::slot) == Some(slot);
        pieces.push(Piece::Slot { rack, index, look, hovered });
        if let (Some(content), true, None) = (content, hovered, before) {
            for (place, action) in actions(rack, &content) {
                let sign = match action {
                    Action::RemoveCharge | Action::Unfit => Sign::Unfit,
                    Action::ChargeInfo | Action::Info => Sign::Info,
                    Action::Power => Sign::Power,
                    Action::Module => Sign::Module(content.type_id),
                };
                let hovered = hover == Some(Target::Action(slot, action));
                buttons.push(Piece::Action { rack, index, place, sign, hovered });
            }
        }
    }
    for (kind, usage) in [(Hardpoint::Turret, simulation.turrets()), (Hardpoint::Launcher, simulation.launchers())] {
        pieces.push(Piece::Hardpoints { kind, used: usage.used as u8, total: usage.total as u8 });
    }
    for (index, mode) in modes(simulation).enumerate() {
        let active = simulation.fit().ship.mode == Some(mode);
        pieces.push(Piece::Mode { index: index as u8, active, hovered: hover == Some(Target::Mode(mode)) });
    }
    for (resource, used, total) in [
        (Resource::Cpu, "cpuLoad", "cpuOutput"),
        (Resource::Power, "powerLoad", "powerOutput"),
        (Resource::Calibration, "upgradeLoad", "upgradeCapacity"),
    ] {
        let value = |name| simulation.ship(name).unwrap_or(0.0);
        pieces.push(gauge(resource, Usage { used: value(used), total: value(total) }));
    }
    pieces.push(Piece::Scales);
    pieces.extend(buttons);
    pieces
}

/// The buttons of a slot from the outside in, each with its place in the row.
fn actions(rack: Rack, content: &SlotContent) -> impl Iterator<Item = (u8, Action)> + use<> {
    let of_charge = [Action::RemoveCharge, Action::ChargeInfo, Action::Module].into_iter();
    let of_charge = of_charge.filter({
        let is_loaded = content.charge.is_some();
        move |_| is_loaded
    });
    // A subsystem is always on.
    let power = (rack != Rack::Subsystem).then_some(Action::Power);
    of_charge.chain([Action::Unfit, Action::Info]).chain(power).enumerate().map(|(place, action)| (place as u8, action))
}

fn action_place(rack: Rack, index: u8, place: u8) -> (f32, f32) {
    polar(slot_angle(rack, index), ACTION_RADIUS - f32::from(place) * ACTION_SIZE)
}

/// What the keys reach, with its middle and size: each slot with its buttons, and then the modes.
pub fn targets(simulation: &Simulation) -> Vec<(Target, (f32, f32), f32)> {
    let mut targets = Vec::new();
    for (rack, index) in places(simulation) {
        let slot = rack.slot(index);
        let content = simulation.content(slot);
        if index >= simulation.slots(rack) && content.is_none() {
            continue;
        }
        targets.push((Target::Slot(slot), polar(slot_angle(rack, index), SLOT_RADIUS), SLOT_SIZE));
        for (place, action) in content.iter().flat_map(|content| actions(rack, content)) {
            targets.push((Target::Action(slot, action), action_place(rack, index, place), ACTION_SIZE));
        }
    }
    for (mode, angle) in modes(simulation).zip(MODE_ANGLES) {
        targets.push((Target::Mode(mode), polar(angle, MODE_RADIUS), MODE_SIZE));
    }
    targets
}

/// Whether a place is between a slot and its innermost button; as wide as the inner edge of the slot.
fn is_on_bridge(rack: Rack, index: u8, content: &SlotContent, (x, y): (f32, f32)) -> bool {
    let (sin, cos) = slot_angle(rack, index).to_radians().sin_cos();
    let (across, out) = (x * cos + y * sin, x * sin - y * cos);
    let last = actions(rack, content).count() - 1;
    let innermost = ACTION_RADIUS - last as f32 * ACTION_SIZE - ACTION_SIZE / 2.0;
    across.abs() <= SLOT_SIZE * (0.797 - 0.203) / 2.0 && (innermost..=SLOT_RADIUS).contains(&out)
}

/// What is at a place in EVE's pixels from the middle of the wheel. The buttons are only there for the slot the
/// pointer is on already.
pub fn hit(simulation: &Simulation, before: Option<Target>, (x, y): (f32, f32)) -> Option<Target> {
    if let Some((slot, (rack, index))) = before.and_then(Target::slot).and_then(|slot| Some((slot, Rack::of(slot)?)))
        && let Some(content) = simulation.content(slot)
    {
        for (place, action) in actions(rack, &content) {
            let (action_x, action_y) = action_place(rack, index, place);
            if (x - action_x).abs().max((y - action_y).abs()) <= ACTION_SIZE / 2.0 {
                return Some(Target::Action(slot, action));
            }
        }
        // Over the slots next to it, but under itself.
        if slot_at(simulation, (x, y)) != Some(slot) && is_on_bridge(rack, index, &content, (x, y)) {
            return Some(Target::Bridge(slot));
        }
    }
    for (mode, angle) in modes(simulation).zip(MODE_ANGLES) {
        let (mode_x, mode_y) = polar(angle, MODE_RADIUS);
        if (x - mode_x).hypot(y - mode_y) < MODE_SIZE / 2.0 {
            return Some(Target::Mode(mode));
        }
    }
    let slot = slot_at(simulation, (x, y))?;
    Some(Target::Slot(slot))
}

/// A slot the ship has, or that holds something.
pub fn slot_at(simulation: &Simulation, (x, y): (f32, f32)) -> Option<Slot> {
    if !(INNER_RADIUS..OUTER_RADIUS).contains(&x.hypot(y)) {
        return None;
    }
    let angle = x.atan2(-y).to_degrees();
    places(simulation)
        .filter(|&(rack, index)| index < simulation.slots(rack) || simulation.content(rack.slot(index)).is_some())
        .find(|&(rack, index)| {
            let (middle, step) = (slot_angle(rack, index), layout(rack).1);
            let away = (angle - middle + 540.0).rem_euclid(360.0) - 180.0;
            away.abs() < step / 2.0
        })
        .map(|(rack, index)| rack.slot(index))
}

/// Where the tooltip of a target goes, and whether it is below that place. That of a slot stays clear of its buttons:
/// past the innermost at the top and bottom of the wheel, and away from the middle at the sides.
pub fn tooltip_place(simulation: &Simulation, target: Target) -> ((f32, f32), bool) {
    let ((x, y), half) = match target {
        Target::Slot(slot) | Target::Bridge(slot) => {
            let (rack, index) = Rack::of(slot).unwrap_or((Rack::High, 0));
            let (x, y) = polar(slot_angle(rack, index), SLOT_RADIUS);
            if x.abs() >= y.abs() {
                let below = y > 0.0;
                return ((x, y + if below { SLOT_SIZE / 2.0 } else { -SLOT_SIZE / 2.0 }), below);
            }
            let below = y < 0.0;
            let last =
                simulation.content(slot).and_then(|content| actions(rack, &content).map(|(place, _)| place).max());
            let ((x, y), half) = match last {
                Some(place) => (action_place(rack, index, place), ACTION_SIZE / 2.0),
                None => ((x, y), SLOT_SIZE / 2.0),
            };
            return ((x, y + if below { half } else { -half }), below);
        }
        Target::Action(slot, action) => {
            let (rack, index) = Rack::of(slot).unwrap_or((Rack::High, 0));
            let place = simulation
                .content(slot)
                .and_then(|content| actions(rack, &content).find(|&(_, one)| one == action).map(|(place, _)| place));
            (action_place(rack, index, place.unwrap_or(0)), ACTION_SIZE / 2.0)
        }
        Target::Mode(mode) => {
            let index = modes(simulation).position(|one| one == mode).unwrap_or(0);
            (polar(MODE_ANGLES[index], MODE_RADIUS), MODE_SIZE / 2.0)
        }
    };
    ((x, y - half), false)
}

/// Of the first slot, and how far it is to the next, in degrees.
fn layout(rack: Rack) -> (f32, f32) {
    match rack {
        Rack::High => (-35.1, 10.25),
        Rack::Medium => (54.0, 10.25),
        Rack::Low => (142.9, 10.25),
        Rack::Rig => (-73.25, 10.25),
        // Services are below the wheel.
        Rack::Subsystem | Rack::Service => (-126.5, 12.667),
    }
}

pub fn slot_angle(rack: Rack, index: u8) -> f32 {
    let (first, step) = layout(rack);
    first + f32::from(index) * step
}

/// The slots shown: all of the racks every ship has, and of the others those there are.
fn places(simulation: &Simulation) -> impl Iterator<Item = (Rack, u8)> {
    RACKS.into_iter().flat_map(move |(rack, most)| {
        (0..most)
            .filter(move |&index| {
                !matches!(rack, Rack::Rig | Rack::Subsystem)
                    || index < simulation.slots(rack)
                    || simulation.content(rack.slot(index)).is_some()
            })
            .map(move |index| (rack, index))
    })
}

fn modes(simulation: &Simulation) -> impl Iterator<Item = i32> {
    simulation.game().modes(simulation.fit().ship.type_id).into_iter().take(MODE_ANGLES.len())
}

fn look(content: &SlotContent) -> Look {
    Look::Fitted {
        icon: content.charge.unwrap_or(content.type_id),
        light: match content.state {
            State::Offline => Light::Offline,
            State::Online => Light::Online,
            State::Active => Light::Active,
            State::Overload => Light::Overload,
        },
        activatable: matches!(content.max_state, State::Active | State::Overload),
        ammo: content.takes_charges.then_some(content.charge.is_some()),
        mutated: content.mutated,
    }
}

fn gauge(resource: Resource, usage: Usage) -> Piece {
    let share = if usage.total > 0.0 {
        (usage.used / usage.total).clamp(0.0, 1.0)
    } else {
        f64::from(u8::from(usage.used > 0.0))
    };
    Piece::Gauge { resource, permille: (share * 1000.0).round() as u16, over: usage.used > usage.total }
}

impl Piece {
    /// Draws it, with `scale` pixels of the screen for each of EVE's.
    pub fn bake(self, textures: &Textures, scale: f32) -> Baked {
        let ui = |name: &str| textures.ui(&format!("classes/fitting/{name}"));
        let canvas = match self {
            Self::Rings => {
                let mut canvas = Canvas::new((0.0, 0.0), TEXTURE_SIZE, scale);
                let rings = ui("fittingbase");
                canvas.square((0.0, 0.0), TEXTURE_SIZE, 0.0, |u, v| sample(&rings, u, v));
                // The website adds this light to what is behind it; GPUI cannot, and white over it comes close.
                let edges = ui("fittingbase_dotproduct");
                canvas.square((0.0, 0.0), TEXTURE_SIZE, 0.0, |u, v| {
                    let [red, _, _, alpha] = sample(&edges, u, v);
                    [(0.744 * (red + 1.0 - alpha)).min(1.0) * alpha; 4]
                });
                canvas
            }
            Self::Scales => {
                let mut canvas = Canvas::new((0.0, 0.0), TEXTURE_SIZE, scale);
                let scales = ui("fittingbase_overlay");
                canvas.square((0.0, 0.0), TEXTURE_SIZE, 0.0, |u, v| fade(sample(&scales, u, v), 0.6));
                canvas
            }
            Self::Marker(rack) => {
                let (angle, name) = match rack {
                    Rack::Medium => (45.0, "med"),
                    Rack::Low => (135.0, "low"),
                    _ => (-43.0, "high"),
                };
                let marker = textures.ui(&format!("classes/radialmenu/fitting/{name}"));
                let at = polar(angle, 243.0);
                let mut canvas = Canvas::new(at, 20.0, scale);
                canvas.square(at, 20.0, 0.0, |u, v| sample(&marker, u, v));
                canvas
            }
            Self::Slot { rack, index, look, hovered } => {
                let angle = slot_angle(rack, index);
                let mut canvas = Canvas::new(polar(angle, SLOT_RADIUS), 1.5 * SLOT_SIZE, scale);
                draw_slot(&mut canvas, textures, rack, angle, look, hovered);
                canvas
            }
            Self::Action { rack, index, place, sign, hovered } => {
                let at = action_place(rack, index, place);
                let mut canvas = Canvas::new(at, ACTION_SIZE, scale);
                let icon = match sign {
                    Sign::Unfit => textures.ui("icons/38_16_200"),
                    Sign::Info => textures.ui("icons/38_16_208"),
                    Sign::Power => textures.ui("icons/38_16_207"),
                    Sign::Module(type_id) => textures.type_icon(type_id),
                };
                let opacity = if hovered || matches!(sign, Sign::Module(_)) { 1.0 } else { 0.7 };
                canvas.square(at, ACTION_SIZE, 0.0, |u, v| fade(sample(&icon, u, v), opacity));
                canvas
            }
            Self::Hardpoints { kind, used, total } => {
                let (name, angle, first, step) = match kind {
                    Hardpoint::Turret => ("iconturrethardpoint", -43.0, -38.5, 3.0),
                    Hardpoint::Launcher => ("iconlauncherhardpoint", 45.0, 40.5, -3.0),
                };
                // Around the icon and up to eight dots.
                let middle = polar(first + 3.0 * step, 275.0);
                let mut canvas = Canvas::new(middle, 130.0, scale);
                let icon = ui(name);
                canvas.square(polar(angle, 275.5), 16.0, 0.0, |u, v| sample(&icon, u, v));
                for index in 0..total {
                    let dot = ui(if index < used { "slottaken" } else { "slotleft" });
                    let at = polar(first + f32::from(index) * step, 277.0);
                    canvas.square(at, 16.0, 0.0, |u, v| sample(&dot, u, v));
                }
                canvas
            }
            Self::Mode { index, active, hovered } => {
                let index = usize::from(index);
                let at = polar(MODE_ANGLES[index], MODE_RADIUS);
                let mut canvas = Canvas::new(at, MODE_SIZE, scale);
                let (colour, alpha) = match (active, hovered) {
                    (true, _) => (theme::BUTTON_ACTIVE_EDGE, 0.55),
                    (false, true) => (0xffffff, 0.1),
                    (false, false) => (0x1c1e20, 0.85),
                };
                // EVE lets the light of the active one fade out from further in.
                let solid = if active { 0.7 } else { 0.9 };
                canvas.square(at, MODE_SIZE, 0.0, |u, v| {
                    let away = (u - 0.5).hypot(v - 0.5) * 2.0;
                    tint(colour, alpha * ((1.0 - away) / (1.0 - solid)).clamp(0.0, 1.0))
                });
                let icon = textures.ui(["icons/defence", "icons/target", "icons/speed"][index]);
                canvas.square(at, MODE_SIZE, 0.0, |u, v| sample(&icon, u, v));
                canvas
            }
            Self::Gauge { resource, permille, over } => {
                let share = f32::from(permille) / 1000.0;
                draw_gauge(&ui("fittingbase_gauge"), resource, share, over, scale)
            }
        };
        let ([left, top], [width, height], bgra) = canvas.finish();
        Baked {
            bounds: gpui::Bounds { origin: point(left as f32, top as f32), size: size(width as f32, height as f32) },
            image: render_image(width, height, bgra),
        }
    }
}

fn draw_slot(canvas: &mut Canvas, textures: &Textures, rack: Rack, angle: f32, look: Look, hovered: bool) {
    let ui = |name: &str| textures.ui(&format!("classes/fitting/{name}"));
    let at = polar(angle, SLOT_RADIUS);
    let mut masked = |name: &str, colour: u32, opacity: f32| {
        let mask = ui(name);
        canvas.square(at, SLOT_SIZE, angle, |u, v| {
            if is_in_slot(u, v) { tint(colour, sample(&mask, u, v)[3] * opacity) } else { CLEAR }
        });
    };
    if let Look::Preview { icon } = look {
        masked("moduleslotfill", theme::BUTTON_ACTIVE_EDGE, 0.15);
        masked("moduleframedots", theme::BUTTON_ACTIVE_EDGE, 1.0);
        let icon = textures.type_icon(icon);
        canvas.square(polar(angle, ICON_RADIUS), 48.0, 0.0, |u, v| {
            let [red, green, blue, alpha] = sample(&icon, u, v);
            // Cooler than what is fitted.
            fade([0.7 * red, 0.9 * green, blue, alpha], 0.8)
        });
        return;
    }
    let Look::Fitted { icon, light, activatable, ammo, mutated } = look else {
        let available = look == Look::Empty;
        if available && hovered {
            masked("moduleslotfill", theme::STATE_ONLINE, 0.2);
        }
        masked("moduleframe", theme::STATE_ONLINE, if available { 0.75 } else { 0.1 });
        if available {
            let (name, size) = match rack {
                Rack::High => ("filtericonhighslot_32", 20.0),
                Rack::Medium => ("filtericonmediumslot_32", 20.0),
                Rack::Low => ("filtericonlowslot", 20.0),
                Rack::Rig | Rack::Subsystem | Rack::Service => ("filtericonrigslot", 24.0),
            };
            let icon = ui(name);
            canvas.square(polar(angle, ICON_RADIUS), size, angle, |u, v| sample(&icon, u, v));
        }
        return;
    };

    let (colour, opacity) = match light {
        Light::Offline => (theme::STATE_ONLINE, 0.3),
        Light::Online => (theme::STATE_ONLINE, 1.0),
        Light::Active => (theme::STATE_ACTIVE, 1.0),
        Light::Overload => (theme::STATE_OVERLOAD, 1.0),
    };
    let frame = match (light, activatable) {
        (Light::Overload, _) => "slotoverheated",
        (_, true) => "slotactive",
        (_, false) => "slotpassive",
    };
    masked("moduleslotfill", colour, opacity * if hovered { 0.3 } else { 0.15 });
    masked(frame, colour, opacity);
    if mutated {
        let bar = polar(angle, SLOT_RADIUS + SLOT_SIZE / 2.0 - 4.5);
        canvas.square(bar, 16.0, angle, |_, v| {
            if (v - 0.5).abs() < 1.5 / 16.0 { tint(theme::MUTATED, opacity) } else { CLEAR }
        });
    }
    if let Some(loaded) = ammo {
        for offset in [-3.6, -1.2, 1.2, 3.6] {
            let angle = angle + offset;
            canvas.square(polar(angle, AMMO_RADIUS), AMMO_LENGTH, angle, |u, v| ammo_bar(u, v, loaded, opacity));
        }
    }
    let icon = textures.type_icon(icon);
    canvas.square(polar(angle, ICON_RADIUS), 48.0, 0.0, |u, v| fade(sample(&icon, u, v), opacity));
}

/// Keeps the textures of neighbouring slots from overlapping.
fn is_in_slot(u: f32, v: f32) -> bool {
    let down = (v - 0.01) / (0.859 - 0.01);
    let inset = 0.149 + (0.203 - 0.149) * down;
    (0.0..=1.0).contains(&down) && (inset..=1.0 - inset).contains(&u)
}

const AMMO_LENGTH: f32 = 10.5;

/// A bar with round ends: solid when loaded, and else an outline.
fn ammo_bar(u: f32, v: f32, loaded: bool, opacity: f32) -> Colour {
    const RADIUS: f32 = 2.25;
    let (x, y) = ((u - 0.5).abs() * AMMO_LENGTH, (v - 0.5) * AMMO_LENGTH);
    let away = (x - (AMMO_LENGTH / 2.0 - RADIUS)).max(0.0).hypot(y);
    if away > RADIUS {
        CLEAR
    } else if loaded {
        tint(theme::TEXT, opacity)
    } else if away > RADIUS - 1.0 {
        tint(theme::MUTED, 0.6 * opacity)
    } else {
        CLEAR
    }
}

/// Fills the arc of a gauge, of which the texture holds the bottom right quarter.
fn draw_gauge(texture: &image::RgbaImage, resource: Resource, share: f32, over: bool, scale: f32) -> Canvas {
    // Where the arc starts, and how long it is when full, in degrees; the CPU's mirrored, as it goes the other way.
    let (from, length, colour) = match resource {
        Resource::Cpu => (134.5, 44.3, theme::GAUGE_CPU),
        Resource::Power => (135.0, 45.0, theme::GAUGE_POWER),
        Resource::Calibration => (133.0, 30.5, theme::GAUGE_CALIBRATION),
    };
    let colour = if over { theme::STATE_OVERLOAD } else { colour };
    let quarter = TEXTURE_SIZE / 4.0 * if resource == Resource::Calibration { -1.0 } else { 1.0 };
    let mut canvas = Canvas::new((quarter, quarter), TEXTURE_SIZE / 2.0, scale);
    canvas.square((0.0, 0.0), TEXTURE_SIZE, 0.0, |u, v| {
        let (x, y) = (u - 0.5, v - 0.5);
        let (x, y) = match resource {
            Resource::Cpu => (x, y),
            Resource::Power => (y, x),
            Resource::Calibration => (-x, -y),
        };
        let angle = x.atan2(-y).to_degrees();
        if x < 0.0 || y < 0.0 || !(from - length * share..=from).contains(&angle) {
            return CLEAR;
        }
        tint(colour, sample(texture, x * 2.0, y * 2.0)[3])
    });
    canvas
}
