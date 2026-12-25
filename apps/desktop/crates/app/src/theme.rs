//! The colours of the website's theme.

use gpui::{Rgba, rgb, rgba};

pub const BACKGROUND: u32 = 0x0b0d0f;
pub const SURFACE: u32 = 0x16191c;
pub const BORDER: u32 = 0x3a3f44;
pub const TEXT: u32 = 0xd8dde2;
pub const MUTED: u32 = 0x8a9096;
pub const GOOD: u32 = 0x8cc068;
pub const BAD: u32 = 0xfb444a;

pub const STATS_HEADER: u32 = 0x222324;
pub const RESISTANCE: u32 = 0x1f2326;
/// EM, thermal, kinetic and explosive.
pub const DAMAGE: [u32; 4] = [0x1e71a1, 0xa01e1e, 0x858585, 0x9f6f1e];

pub const BUTTON: u32 = 0x141e21;
pub const BUTTON_EDGE: u32 = 0x27424a;
pub const BUTTON_ACTIVE: u32 = 0x366370;
pub const BUTTON_ACTIVE_EDGE: u32 = 0x57a6be;

pub const STATE_ONLINE: u32 = 0x999999;
pub const STATE_ACTIVE: u32 = 0x8ae04a;
pub const STATE_OVERLOAD: u32 = 0xfd2d2d;
pub const MUTATED: u32 = 0xb06cff;

pub const GAUGE_CPU: u32 = 0x2a504f;
pub const GAUGE_POWER: u32 = 0x541208;
pub const GAUGE_CALIBRATION: u32 = 0x3d4547;

const CAPACITOR_LOW: u32 = 0x461a0d;
const CAPACITOR_HIGH: u32 = 0xf05a32;

pub fn capacitor_empty() -> Rgba {
    rgba(0x404040bf)
}

/// The lit cells, for a capacitor that settles at `level` of 1.
pub fn capacitor_lit(level: f32) -> Rgba {
    let (low, high) = (rgb(CAPACITOR_LOW), rgb(CAPACITOR_HIGH));
    let mix = |low: f32, high: f32| low + (high - low) * level;
    Rgba { r: mix(low.r, high.r), g: mix(low.g, high.g), b: mix(low.b, high.b), a: 1.0 }
}

pub fn alpha(colour: u32, alpha: f32) -> Rgba {
    Rgba { a: alpha, ..rgb(colour) }
}
