//! Where the parts of the window are, and how large: a panel at each side, and the centre block with the wheel between.

use gpui::{Bounds, Global, Pixels, Point, Size, point, px, size};

use super::{WHEEL, wheel::UNITS};
use crate::placement::Span;

/// The centre block in EVE's pixels: the wheel, what is around it, and the tabs of the panels.
pub const CENTRE: (f32, f32) = (689.0, 694.0);
/// Above the panels, below them, and left of the item browser.
pub const TOP: f32 = 12.0;
const BOTTOM: f32 = 16.0;
const LEFT: f32 = 15.0;
const CENTRE_SCALES: (f32, f32) = (0.1, 3.0);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Panel {
    Browser,
    Statistics,
}

impl Panel {
    /// With its margins.
    pub fn width(self) -> f32 {
        match self {
            Self::Browser => 408.0,
            Self::Statistics => 283.0,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Shown {
    pub browser: bool,
    pub statistics: bool,
}

impl Shown {
    pub fn has(self, panel: Panel) -> bool {
        match panel {
            Panel::Browser => self.browser,
            Panel::Statistics => self.statistics,
        }
    }

    pub fn toggle(&mut self, panel: Panel) {
        match panel {
            Panel::Browser => self.browser ^= true,
            Panel::Statistics => self.statistics ^= true,
        }
    }

    fn width(self, panel: Panel) -> f32 {
        if self.has(panel) { panel.width() } else { 0.0 }
    }
}

/// Of the window as last drawn, for what handles the pointer.
#[derive(Clone, Copy, Debug)]
pub struct Arrangement {
    /// Pixels of the window for each of EVE's, in the panels and in the centre.
    pub panel: f32,
    pub centre: f32,
    /// Of the centre block, in the window.
    origin: Point<Pixels>,
    /// Of the layout, below the tabs.
    top: Pixels,
    viewport: Size<Pixels>,
    shown: Shown,
}

impl Global for Arrangement {}

impl Arrangement {
    /// With how high what is `above` the layout is, at the scale of the panels.
    pub fn new(viewport: Size<Pixels>, above: f32, shown: Shown) -> Self {
        let width = f32::from(viewport.width);
        let (left, right) = (shown.width(Panel::Browser), shown.width(Panel::Statistics));
        // The panels never grow, and scroll when the window is low.
        let panel = (width / (left + right + CENTRE.0)).clamp(CENTRE_SCALES.0, 1.0);
        let top = above * panel;
        let height = f32::from(viewport.height) - top;
        let room = width - (left + right) * panel;
        let centre = (room / CENTRE.0).min(height / CENTRE.1).clamp(CENTRE_SCALES.0, CENTRE_SCALES.1);
        let (x, y) = (left * panel + (room - CENTRE.0 * centre) / 2.0, top + (height - CENTRE.1 * centre) / 2.0);
        Self { panel, centre, origin: point(px(x), px(y)), top: px(top), viewport, shown }
    }

    /// Of the centre block, in the layout.
    pub fn origin(&self) -> Point<Pixels> {
        self.origin - point(px(0.0), self.top)
    }

    /// In the window, of a place in the centre block.
    pub fn place(&self, (x, y): (f32, f32)) -> Point<Pixels> {
        self.origin + point(px(x * self.centre), px(y * self.centre))
    }

    /// In the centre block, of a place in the window.
    pub fn locate(&self, position: Point<Pixels>) -> (f32, f32) {
        let from = position - self.origin;
        (f32::from(from.x) / self.centre, f32::from(from.y) / self.centre)
    }

    /// In the window, of a square around a place in the centre block.
    pub fn square(&self, (x, y): (f32, f32), side: f32) -> Bounds<Pixels> {
        let corner = self.place((x - side / 2.0, y - side / 2.0));
        Bounds::new(corner, size(px(side * self.centre), px(side * self.centre)))
    }

    /// Left of it is what opens to the right of its anchor, towards the middle of the wheel.
    pub fn wheel_middle(&self) -> Pixels {
        self.place((WHEEL.0 + UNITS / 2.0, 0.0)).x
    }

    /// Where the item browser is in the window, when it is shown.
    pub fn browser(&self) -> Option<Bounds<Pixels>> {
        let corner = point(px(LEFT * self.panel), self.top + px(TOP * self.panel));
        let width = px((Panel::Browser.width() - LEFT) * self.panel);
        let height = self.viewport.height - self.top - px((TOP + BOTTOM) * self.panel);
        self.shown.browser.then(|| Bounds::new(corner, size(width, height)))
    }

    /// The window once `panel` is shown or hidden, keeping the centre where it is on a display that has room.
    pub fn resized(&self, window: Span, panel: Panel, display: Option<Span>) -> Span {
        let opens = !self.shown.has(panel);
        // Also what it will take, as the scale of the panels stays the same.
        let change = panel.width() * self.panel * if opens { 1.0 } else { -1.0 };
        let mut width = window.width + change;
        let mut x = if panel == Panel::Browser { window.x - change } else { window.x };
        if let Some(display) = display.filter(|_| opens) {
            width = width.min(display.width);
            x = x.min(display.x + display.width - width).max(display.x);
        }
        Span { x, width }
    }
}

/// The item browser, from the left edge and the top.
pub fn browser_place() -> (f32, f32, f32, f32) {
    (LEFT, TOP, Panel::Browser.width() - LEFT, BOTTOM)
}

#[cfg(test)]
mod tests {
    use super::*;

    const BOTH: Shown = Shown { browser: true, statistics: true };
    const NEITHER: Shown = Shown { browser: false, statistics: false };

    fn arrange(width: f32, height: f32, shown: Shown) -> Arrangement {
        Arrangement::new(size(px(width), px(height)), 0.0, shown)
    }

    /// The scale of the panels, that of the centre and where it starts.
    fn assert_arranged(found: Arrangement, (panel, centre, x, y): (f32, f32, f32, f32)) {
        let found = [found.panel, found.centre, found.origin.x.into(), found.origin.y.into()];
        for (found, expected) in found.into_iter().zip([panel, centre, x, y]) {
            assert!((found - expected).abs() < 0.01, "{found} is not {expected}");
        }
    }

    #[test]
    fn sizes() {
        assert_arranged(arrange(1380.0, 694.0, BOTH), (1.0, 1.0, 408.0, 0.0));
        assert_arranged(arrange(1835.0, 690.0, BOTH), (1.0, 0.9942, 637.49, 0.0));
        assert_arranged(arrange(1373.0, 955.0, BOTH), (0.9949, 0.9949, 405.94, 132.26));
        // Narrow: all as wide as it gets, and the centre in the middle of the height.
        assert_arranged(arrange(1000.0, 600.0, BOTH), (0.7246, 0.7246, 295.65, 48.55));
        // Low and narrow: the centre is limited by the height, and has room at its sides.
        assert_arranged(arrange(1000.0, 347.0, BOTH), (0.7246, 0.5, 373.04, 0.0));
        assert_arranged(arrange(700.0, 1400.0, BOTH), (0.5072, 0.5072, 206.96, 523.99));
        // Very wide and very large.
        assert_arranged(arrange(3440.0, 694.0, BOTH), (1.0, 1.0, 1438.0, 0.0));
        assert_arranged(arrange(2560.0, 1300.0, BOTH), (1.0, 1.8732, 697.18, 0.0));
        assert_arranged(arrange(5000.0, 3000.0, BOTH), (1.0, 3.0, 1529.0, 459.0));
        assert_arranged(arrange(689.0, 694.0, NEITHER), (1.0, 1.0, 0.0, 0.0));
        assert_arranged(arrange(1380.0, 694.0, NEITHER), (1.0, 1.0, 345.5, 0.0));
    }

    #[test]
    fn leaves_room_for_the_tabs() {
        let wide = Arrangement::new(size(px(1380.0), px(730.0)), 36.0, BOTH);
        assert_arranged(wide, (1.0, 1.0, 408.0, 36.0));
        assert_eq!(wide.origin(), point(px(408.0), px(0.0)));
        assert_eq!(wide.browser(), Some(Bounds::new(point(px(15.0), px(48.0)), size(px(393.0), px(666.0)))));
        // They are as large as the panels.
        let small = Arrangement::new(size(px(690.0), px(365.0)), 36.0, BOTH);
        assert_arranged(small, (0.5, 0.5, 204.0, 18.0));
    }

    /// Where the centre is on the screen, and how large.
    fn on_screen(window: Span, height: f32, shown: Shown) -> (f32, f32) {
        let arranged = arrange(window.width, height, shown);
        (window.x + f32::from(arranged.origin.x), arranged.centre)
    }

    #[test]
    fn toggling_keeps_the_centre_in_place() {
        let display = Some(Span { x: 0.0, width: 3000.0 });
        for (width, height) in [(1380.0, 694.0), (1835.0, 690.0), (1000.0, 600.0), (1000.0, 347.0), (2560.0, 1300.0)] {
            for panel in [Panel::Browser, Panel::Statistics] {
                let window = Span { x: 300.0, width };
                let mut shown = BOTH;
                let closed = arrange(width, height, shown).resized(window, panel, display);
                let before = on_screen(window, height, shown);
                shown.toggle(panel);
                let after = on_screen(closed, height, shown);
                assert!(
                    (before.0 - after.0).abs() < 0.01 && (before.1 - after.1).abs() < 0.001,
                    "{before:?} {after:?}"
                );

                let opened = arrange(closed.width, height, shown).resized(closed, panel, display);
                assert!((opened.x - window.x).abs() < 0.01 && (opened.width - window.width).abs() < 0.01);
            }
        }
    }

    #[test]
    fn opening_stays_on_the_display() {
        let display = Some(Span { x: 100.0, width: 1200.0 });
        let none = arrange(689.0, 694.0, NEITHER);
        let window = |x| Span { x, width: 689.0 };
        // Past the left edge, and past the right one.
        assert_eq!(none.resized(window(150.0), Panel::Browser, display), Span { x: 100.0, width: 1097.0 });
        assert_eq!(none.resized(window(600.0), Panel::Statistics, display), Span { x: 328.0, width: 972.0 });
        // Wider than the display.
        let one = arrange(1097.0, 694.0, Shown { browser: true, statistics: false });
        let window = Span { x: 150.0, width: 1097.0 };
        assert_eq!(one.resized(window, Panel::Statistics, display), Span { x: 100.0, width: 1200.0 });
        // Closing moves nothing back onto it.
        let both = arrange(1380.0, 694.0, BOTH);
        let window = Span { x: -200.0, width: 1380.0 };
        assert_eq!(both.resized(window, Panel::Statistics, display), Span { x: -200.0, width: 1097.0 });
    }
}
