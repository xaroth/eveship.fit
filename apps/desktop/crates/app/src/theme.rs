//! The colours of the website's theme.

use gpui::{Rgba, rgb, rgba};

pub const BACKGROUND: u32 = 0x0b0d0f;
pub const SURFACE: u32 = 0x16191c;
pub const BORDER: u32 = 0x3a3f44;
pub const SURFACE_RAISED: u32 = 0x1f2327;
pub const TEXT: u32 = 0xd8dde2;
pub const MUTED: u32 = 0x8a9096;
pub const GOOD: u32 = 0x8cc068;
pub const BAD: u32 = 0xfb444a;

pub const MENU: u32 = 0x0a0a0a;
pub const MENU_HOVER: u32 = 0x292929;
pub const TAB: u32 = 0x2d2e2f;
pub const TAB_ACTIVE: u32 = 0x263d47;
pub const TAB_HOVER: u32 = 0x393b3d;
pub const INPUT: u32 = 0x0b0c0c;
pub const INPUT_BORDER: u32 = 0x222324;
pub const TREE_HEADER: u32 = 0x222324;
pub const TREE_HOVER: u32 = 0x192024;
pub const FLYABLE: u32 = 0x00cef6;

pub const VIOLATION_ERROR: u32 = 0xfd2d2d;
pub const VIOLATION_SKILL: u32 = 0xff7f00;
pub const VIOLATION_NOTICE: u32 = TEXT;

pub const BAY_HOVER: u32 = 0x161f24;
/// Around the count of a bay row, and while it is typed in.
pub const SPINNER_EDGE: u32 = 0x161718;
pub const SPINNER_FOCUS: u32 = 0x1a2629;
pub const SPINNER_FOCUS_EDGE: u32 = 0x273437;
pub const DRONE_BOX: u32 = 0x193036;
pub const DRONE_BOX_OPEN: u32 = 0x2b4f59;
pub const DRONE_BOX_EMPTY: u32 = 0x0d1213;

pub const HISTORY: u32 = 0x070707;
pub const HISTORY_BORDER: u32 = 0x1f1f1f;
pub const HISTORY_ENTRY: u32 = 0x636363;
pub const HISTORY_ENTRY_ALT: u32 = 0x888888;
pub const HISTORY_CURRENT: u32 = 0xbfbfbf;

pub const AUGMENTATION: u32 = 0x0d1213;
pub const AUGMENTATION_HOVER: u32 = 0x1a2a2d;
pub const AUGMENTATION_EDGE: u32 = 0x2b3337;
pub const AUGMENTATION_FILLED_EDGE: u32 = 0x3d5960;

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
