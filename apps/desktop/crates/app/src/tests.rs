//! Drives the whole app without a display. Needs a GPU, or lavapipe; downloads the data the first time.

use std::collections::HashMap;
use std::path::Path;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use anyhow::{Context as _, Result};
use fitting::{Slot, State, Subject};
use gpui::{
    App, AppContext, ClipboardItem, Entity, HeadlessAppContext, KeyUpEvent, Keystroke, Modifiers, MouseButton,
    MouseDownEvent, MouseMoveEvent, MouseUpEvent, Pixels, PlatformInput, Point, ScrollDelta, ScrollEvent, WindowHandle,
    point, px, size,
};

use crate::{
    clients::Clients,
    ingame::{
        Ingame,
        arrange::{Arrangement, TOP},
        browser::Listing,
    },
    layout::{Layout, Shared},
    root::{self, Dirs, Root},
    tabs::row::HEIGHT,
};

mod tabs;

const RIFTER: &str = include_str!("../../fitting/tests/rifter.eft");

/// Answers from what it is given, and is offline for the rest, so that no test goes online.
#[derive(Default)]
struct Fake {
    market: Option<online::MarketPrices>,
    /// What zKillboard says each type costs.
    zkillboard: Option<f64>,
    killmail: Option<&'static str>,
    /// Of zKillboard.
    asked: Mutex<Vec<i32>>,
    /// The pages that would have opened in a browser.
    browsed: Mutex<Vec<String>>,
}

impl Clients for Fake {
    fn killmail(&self, _: &str) -> Result<String> {
        self.killmail.map(str::to_owned).context("offline")
    }

    fn market_prices(&self) -> Result<online::MarketPrices> {
        self.market.clone().context("offline")
    }

    fn price(&self, type_id: i32) -> Result<Option<f64>> {
        self.asked.lock().unwrap().push(type_id);
        Ok(Some(self.zkillboard.context("offline")?))
    }

    fn known_price(&self, type_id: i32) -> Option<Option<f64>> {
        self.asked.lock().unwrap().contains(&type_id).then_some(self.zkillboard)
    }

    fn browse(&self, url: &str, _: &App) {
        self.browsed.lock().unwrap().push(url.to_owned());
    }
}

struct Driver {
    cx: HeadlessAppContext,
    window: WindowHandle<Root>,
    data: std::path::PathBuf,
}

impl Driver {
    fn start(name: &str) -> Self {
        Self::with_cache(name, Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/eve-data"))
    }

    fn with_cache(name: &str, cache: std::path::PathBuf) -> Self {
        Self::with(name, cache, Arc::default())
    }

    fn online(name: &str, clients: Arc<Fake>) -> Self {
        Self::with(name, Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/eve-data"), clients)
    }

    fn sized(name: &str, size: (f32, f32)) -> Self {
        let cache = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/eve-data");
        Self::open(name, cache, Arc::default(), size)
    }

    fn with(name: &str, cache: std::path::PathBuf, clients: Arc<Fake>) -> Self {
        Self::open(name, cache, clients, root::SIZE)
    }

    fn open(name: &str, cache: std::path::PathBuf, clients: Arc<Fake>, (width, height): (f32, f32)) -> Self {
        let text = Arc::new(gpui_renderer_wgpu::CosmicTextSystem::new("DejaVu Sans"));
        let mut cx = HeadlessAppContext::with_platform(text, Arc::new(()), gpui_platform::current_headless_renderer);
        let data = std::env::temp_dir().join(format!("eveship-fit-{name}-{}", std::process::id()));
        cx.update(root::init);
        let dirs = Dirs { cache, data: data.clone() };
        let window = cx
            .open_window(size(px(width), px(height)), |window, cx| {
                cx.new(|cx| Root::new(dirs, clients, Layout::default(), window, cx))
            })
            .unwrap();
        // Nothing hears of where the keys are in a window which is not the active one.
        cx.update_window(window.into(), |_, window, _| window.activate_window()).unwrap();
        cx.run_until_parked();
        Self { cx, window, data }
    }

    fn parts(&mut self) -> (Shared, Entity<Ingame>) {
        self.window
            .update(&mut self.cx, |root, _, _| {
                let (shared, layout) = root.parts();
                (shared.clone(), layout.clone().downcast().unwrap())
            })
            .unwrap()
    }

    fn draw(&mut self) {
        self.cx.run_until_parked();
        self.cx.update_window(self.window.into(), |_, window, cx| window.draw(cx).clear(cx)).unwrap();
        self.cx.run_until_parked();
    }

    /// Until everything is drawn, some of which happens on threads GPUI does not know of.
    fn settle(&mut self) {
        let (_, layout) = self.parts();
        let start = Instant::now();
        loop {
            self.draw();
            if self.cx.update(|cx| layout.read(cx).wheel().read(cx).is_ready(cx)) {
                break;
            }
            assert!(start.elapsed() < Duration::from_secs(60), "the wheel is not drawn");
            std::thread::sleep(Duration::from_millis(5));
        }
        // What it notified of is only visible after.
        self.draw();
    }

    fn key(&mut self, key: &'static str) {
        let key = Keystroke::parse(key).unwrap();
        let pressed = key.clone();
        self.cx
            .update_window(self.window.into(), |_, window, cx| {
                window.dispatch_keystroke(pressed, cx);
            })
            .unwrap();
        // What is focused is pressed when the key comes up.
        self.event(PlatformInput::KeyUp(KeyUpEvent { keystroke: key }));
    }

    fn paste(&mut self, text: &str) {
        self.cx.update(|cx| cx.write_to_clipboard(ClipboardItem::new_string(text.to_owned())));
        self.key("ctrl-v");
    }

    /// Of a place in EVE's pixels from the middle of the wheel.
    fn on_wheel(&mut self, at: (f32, f32)) -> Point<Pixels> {
        let (_, layout) = self.parts();
        self.cx.update(|cx| layout.read(cx).wheel().read(cx).position(at))
    }

    fn arrangement(&mut self) -> Arrangement {
        self.cx.update(|cx| *cx.global::<Arrangement>())
    }

    /// Of a place in the panel at the left, as it is at the first size.
    fn in_browser(&mut self, at: Point<Pixels>) -> Point<Pixels> {
        at * self.arrangement().panel
    }

    /// Of a place in the centre block.
    fn in_centre(&mut self, at: (f32, f32)) -> Point<Pixels> {
        self.arrangement().place(at)
    }

    fn scroll(&mut self, position: Point<Pixels>, by: f32) {
        let delta = ScrollDelta::Pixels(point(px(0.0), px(by)));
        self.event(PlatformInput::Scroll(ScrollEvent { position, delta, ..Default::default() }));
    }

    fn event(&mut self, event: PlatformInput) {
        self.cx.update_window(self.window.into(), |_, window, cx| window.dispatch_event(event, cx)).unwrap();
        self.draw();
    }

    fn move_to(&mut self, position: Point<Pixels>, pressed: bool) {
        let pressed_button = pressed.then_some(MouseButton::Left);
        self.event(PlatformInput::MouseMove(MouseMoveEvent { position, pressed_button, ..Default::default() }));
    }

    fn press(&mut self, position: Point<Pixels>, button: MouseButton, modifiers: Modifiers, click_count: usize) {
        let event = MouseDownEvent { button, position, modifiers, click_count, ..Default::default() };
        self.event(PlatformInput::MouseDown(event));
    }

    fn release(&mut self, position: Point<Pixels>, button: MouseButton, modifiers: Modifiers, click_count: usize) {
        self.event(PlatformInput::MouseUp(MouseUpEvent { button, position, modifiers, click_count }));
    }

    fn click(&mut self, position: Point<Pixels>, modifiers: Modifiers) {
        self.move_to(position, false);
        self.press(position, MouseButton::Left, modifiers, 1);
        self.release(position, MouseButton::Left, modifiers, 1);
    }

    fn double_click(&mut self, position: Point<Pixels>) {
        self.click(position, Modifiers::default());
        self.press(position, MouseButton::Left, Modifiers::default(), 2);
        self.release(position, MouseButton::Left, Modifiers::default(), 2);
    }

    fn drag(&mut self, from: Point<Pixels>, to: Point<Pixels>) {
        self.move_to(from, false);
        self.press(from, MouseButton::Left, Modifiers::default(), 1);
        self.move_to(from + point(px(8.0), px(0.0)), true);
        self.move_to(to, true);
        self.move_to(to, true);
    }

    /// Moves along a path in small steps, without a button held.
    fn glide(&mut self, path: &[Point<Pixels>]) {
        self.move_to(path[0], false);
        for leg in path.windows(2) {
            for step in 1..=8 {
                self.move_to(leg[0] + (leg[1] - leg[0]) * (step as f32 / 8.0), false);
            }
        }
        // For the buttons to be drawn.
        self.settle();
    }

    fn drop(&mut self, at: Point<Pixels>) {
        self.release(at, MouseButton::Left, Modifiers::default(), 1);
    }

    fn state(&mut self, slot: Slot) -> Option<State> {
        let (shared, _) = self.parts();
        self.cx.update(|cx| Some(shared.session.read(cx).simulation()?.content(slot)?.state))
    }

    fn ship(&mut self) -> Option<i32> {
        let (shared, _) = self.parts();
        self.cx.update(|cx| Some(shared.session.read(cx).simulation()?.fit().ship.type_id))
    }

    fn type_in(&mut self, slot: Slot) -> Option<String> {
        let (shared, _) = self.parts();
        self.cx.update(|cx| {
            let simulation = shared.session.read(cx).simulation()?;
            simulation.game().type_name(simulation.content(slot)?.type_id).map(str::to_owned)
        })
    }

    fn show(&mut self, listing: Listing) {
        let (_, layout) = self.parts();
        self.cx.update(|cx| {
            let browser = layout.read(cx).browser().clone();
            browser.update(cx, |browser, cx| browser.show(listing, cx));
        });
        self.draw();
    }

    fn search(&mut self, text: &str) {
        let search = self.in_browser(SEARCH);
        self.click(search, Modifiers::default());
        self.cx.update(|cx| cx.write_to_clipboard(ClipboardItem::new_string(text.to_owned())));
        self.key("ctrl-a");
        self.key("ctrl-v");
        self.draw();
    }

    fn screenshot(&mut self, name: &str) -> image::RgbaImage {
        let shot = self.cx.capture_screenshot(self.window.into()).unwrap();
        if let Ok(dir) = std::env::var("SCREENSHOTS") {
            shot.save(Path::new(&dir).join(format!("{name}.png"))).unwrap();
        }
        shot
    }
}

impl Drop for Driver {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.data);
    }
}

const SEARCH: Point<Pixels> = Point { x: px(200.0), y: px(HEIGHT + TOP + 48.0) };
/// The count of the only row in the cargo.
const COUNT: Point<Pixels> = Point { x: px(470.0), y: px(HEIGHT + 535.0) };
/// The first row of the list in the item browser.
const FIRST_ROW: Point<Pixels> = Point { x: px(120.0), y: px(HEIGHT + TOP + 120.0) };
/// The top of that row, in pixels of the screenshot divided by its scale.
const LIST: u32 = (HEIGHT + TOP) as u32 + 108;
/// The middles of the tabs that show and hide the panels, in the centre block.
const BROWSER_TAB: (f32, f32) = (30.0, 173.0);
const STATISTICS_TAB: (f32, f32) = (660.0, 215.0);

fn below(rows: f32) -> Point<Pixels> {
    FIRST_ROW + point(px(0.0), px(rows * 24.0))
}

#[test]
fn shows_a_fit_and_follows_the_mouse() {
    let mut driver = Driver::start("shows");
    driver.settle();
    driver.screenshot("app-empty");
    driver.paste(RIFTER);
    driver.settle();
    let opened = driver.screenshot("app-rifter");

    // The first of the high slots, at -35.1 degrees.
    let slot = driver.on_wheel((-136.9, -194.7));
    let nowhere = driver.on_wheel((0.0, 280.0));
    assert_eq!(driver.state(Slot::High(0)), Some(State::Active));
    driver.click(slot, Modifiers::default());
    assert_eq!(driver.state(Slot::High(0)), Some(State::Overload));
    driver.settle();
    driver.screenshot("app-slot");
    driver.click(slot, Modifiers::shift());
    assert_eq!(driver.state(Slot::High(0)), Some(State::Active));

    driver.press(slot, MouseButton::Right, Modifiers::default(), 1);
    driver.screenshot("app-slot-menu");
    driver.key("escape");
    driver.move_to(nowhere, false);
    driver.settle();
    // The history has one fit more, below the wheel.
    let again = driver.screenshot("app-again");
    let wheel = |shot: &image::RgbaImage| image::imageops::crop_imm(shot, 468, HEIGHT as u32 + 29, 572, 560).to_image();
    assert!(wheel(&again) == wheel(&opened), "the fit is the same as before, and does not look it");

    let (from, to) = (driver.on_wheel((0.0, 0.0)), driver.on_wheel((100.0, 30.0)));
    driver.drag(from, to);
    driver.drop(to);
    driver.settle();
    let rotated = driver.screenshot("app-rotated");
    assert!(wheel(&rotated) != wheel(&opened), "the hull did not rotate");

    let picture = driver.on_wheel((-16.0, 180.0));
    driver.click(picture, Modifiers::default());
    driver.settle();
    let (_, layout) = driver.parts();
    assert!(!driver.cx.update(|cx| layout.read(cx).wheel().read(cx).rotates(cx)), "the picture is not shown");
    driver.screenshot("app-2d");

    driver.paste("[Svipul, Test]");
    driver.settle();
    driver.screenshot("app-svipul");
}

#[test]
fn builds_a_fit_from_the_item_browser() {
    let mut driver = Driver::start("builds");
    driver.settle();
    driver.search("rifter");
    // Frigate, Minmatar and then the hull.
    driver.click(FIRST_ROW, Modifiers::default());
    driver.screenshot("app-search");
    driver.click(below(1.0), Modifiers::default());
    driver.screenshot("app-search-open");
    let (hull, middle) = (below(2.2), driver.on_wheel((0.0, 0.0)));
    driver.drag(hull, middle);
    driver.screenshot("app-drag-hull");
    driver.drop(middle);
    driver.settle();
    assert_eq!(driver.ship(), Some(587));

    // An empty slot opens the modules that go there.
    let low = driver.on_wheel((143.6, 189.8));
    driver.click(low, Modifiers::default());
    driver.settle();
    driver.screenshot("app-slot-filter");
    driver.search("damage control ii");
    driver.move_to(FIRST_ROW, false);
    driver.settle();
    assert_eq!(driver.type_in(Slot::Low(0)), None);
    driver.screenshot("app-preview");
    driver.double_click(FIRST_ROW);
    assert_eq!(driver.type_in(Slot::Low(0)).as_deref(), Some("Damage Control II"));

    driver.drag(FIRST_ROW, low);
    driver.settle();
    driver.screenshot("app-drag-module");
    let elsewhere = point(px(1200.0), px(HEIGHT + 600.0));
    driver.move_to(elsewhere, true);
    driver.drop(elsewhere);
    assert_eq!(driver.type_in(Slot::Low(1)), None);

    for (listing, name) in
        [(Listing::Modules, "app-modules"), (Listing::Charges, "app-charges"), (Listing::Implants, "app-implants")]
    {
        driver.show(listing);
        if listing == Listing::Modules {
            driver.search("");
        }
        driver.settle();
        driver.screenshot(name);
    }
}

#[test]
fn says_what_is_wrong_with_a_paste() {
    let mut driver = Driver::start("paste");
    driver.settle();
    driver.paste("[Not a ship, Test]");
    let (shared, _) = driver.parts();
    assert!(driver.cx.update(|cx| shared.overlays.read(cx).has_dialog()));
    driver.screenshot("app-import");
    driver.key("escape");
    assert!(!driver.cx.update(|cx| shared.overlays.read(cx).has_dialog()));
    assert_eq!(driver.ship(), None);
}

#[test]
fn works_with_every_rack() {
    let mut driver = Driver::start("racks");
    driver.settle();
    for (ship, module) in [("Tengu", ""), ("Thanatos", ""), ("Astrahus", "Standup Cloning Center I")] {
        driver.paste(&format!("[{ship}, Test]\n{module}"));
        driver.settle();
        driver.screenshot(&format!("app-{}", ship.to_lowercase()));
    }
    let service = point(px(586.0), px(HEIGHT + 634.0));
    driver.move_to(service, false);
    driver.settle();
    driver.screenshot("app-service");
    assert_eq!(driver.state(Slot::Service(0)), Some(State::Online));
    let (shared, _) = driver.parts();
    let fuel = |driver: &mut Driver| driver.cx.update(|cx| shared.session.read(cx).simulation().unwrap().fuel());
    assert!(fuel(&mut driver) > 0.0);
    driver.click(service, Modifiers::default());
    assert_eq!(driver.state(Slot::Service(0)), Some(State::Offline));
    assert_eq!(fuel(&mut driver), 0.0);
}

#[test]
fn renames_and_saves_a_fit() {
    let mut driver = Driver::start("tour");
    driver.settle();
    let none = Modifiers::default();
    let at = |x: f32, y: f32| point(px(x), px(HEIGHT + y));
    driver.paste("[Vexor, Test]");
    driver.settle();
    let name = at(470.0, 78.0);
    for (last, expected) in [("escape", "Test"), ("enter", "Renamed")] {
        driver.click(name, none);
        driver.paste("Renamed");
        driver.screenshot("app-rename");
        driver.key(last);
        let (shared, _) = driver.parts();
        let title = driver.cx.update(|cx| shared.session.read(cx).simulation().unwrap().title().to_owned());
        assert_eq!(title, expected);
    }
    driver.click(at(54.0, 662.0), none);
    let (shared, _) = driver.parts();
    assert_eq!(driver.cx.update(|cx| shared.session.read(cx).saved().fits().len()), 1);

    // Cruiser, Gallente, the hull and then the fit.
    driver.search("vexor");
    driver.click(FIRST_ROW, none);
    driver.click(below(1.0), none);
    driver.click(point(px(59.0), below(2.2).y), none);
    driver.settle();
    driver.screenshot("app-fits");
}

/// The top of the row the keys are on, by the colour behind it.
fn marked(shot: &image::RgbaImage) -> Option<u32> {
    let hover = image::Rgba([0x19, 0x20, 0x24, 0xff]);
    (LIST - 2..HEIGHT as u32 + 660).find(|&y| *shot.get_pixel(600, 2 * y) == hover)
}

#[test]
fn walks_the_item_browser_with_the_keys() {
    let mut driver = Driver::start("keys");
    driver.settle();
    let keys = |driver: &mut Driver, keys: &[&'static str]| keys.iter().for_each(|key| driver.key(key));

    // Frigate, Minmatar, Rifter and what is saved for it.
    driver.search("rifter");
    keys(&mut driver, &["down"]);
    assert_eq!(marked(&driver.screenshot("app-keys-first")), Some(LIST));
    keys(&mut driver, &["enter", "down", "right", "right"]);
    assert_eq!(marked(&driver.screenshot("app-keys-hull")), Some(LIST + 48));
    keys(&mut driver, &["right", "right"]);
    assert_eq!(marked(&driver.screenshot("app-keys-leaf")), Some(LIST + 80));
    keys(&mut driver, &["shift-up"]);
    assert_eq!(marked(&driver.screenshot("app-keys-leaf")), Some(LIST + 80));
    keys(&mut driver, &["left"]);
    assert_eq!(marked(&driver.screenshot("app-keys-parent")), Some(LIST + 48));
    keys(&mut driver, &["end"]);
    assert_eq!(marked(&driver.screenshot("app-keys-end")), Some(LIST + 80));
    keys(&mut driver, &["home", "up"]);
    assert_eq!(marked(&driver.screenshot("app-keys-search")), None);
    // Typing is back in the search, which leaves nothing to find.
    keys(&mut driver, &["x"]);
    driver.screenshot("app-keys-typed");

    // A list longer than the room scrolls to the row.
    keys(&mut driver, &["ctrl-a", "backspace", "down", "end"]);
    let last = marked(&driver.screenshot("app-keys-scrolled")).unwrap();
    assert!(last > 400, "the last row is at {last}");
    keys(&mut driver, &["home"]);
    assert_eq!(marked(&driver.screenshot("app-keys-home")), Some(LIST));

    // A click leaves no mark, and the keys go on from its row.
    driver.click(below(1.0), Modifiers::default());
    driver.move_to(point(px(1200.0), px(HEIGHT + 600.0)), false);
    assert_eq!(marked(&driver.screenshot("app-keys-clicked")), None);
    keys(&mut driver, &["left", "down"]);
    assert!(marked(&driver.screenshot("app-keys-after-click")).is_some());

    driver.paste("[Rifter, Test]");
    driver.settle();
    driver.show(Listing::Modules);
    driver.search("damage control ii");
    // After the assault one.
    keys(&mut driver, &["down", "down"]);
    driver.screenshot("app-keys-module");
    keys(&mut driver, &["enter"]);
    assert_eq!(driver.type_in(Slot::Low(0)).as_deref(), Some("Damage Control II"));
    keys(&mut driver, &["space"]);
    driver.settle();
    driver.screenshot("app-keys-fitted");
    driver.paste("[Vexor, Test]");
    driver.settle();
    assert_eq!(driver.ship(), Some(626));
}

#[test]
fn launches_and_manages_fighters() {
    let mut driver = Driver::start("fighters");
    driver.settle();
    let none = Modifiers::default();
    let at = |x: f32, y: f32| point(px(x), px(HEIGHT + y));
    let squadron = |driver: &mut Driver, tube| {
        let (shared, _) = driver.parts();
        driver.cx.update(|cx| shared.session.read(cx).simulation().unwrap().squadron(tube).map(|one| one.quantity))
    };
    let elsewhere = at(1200.0, 600.0);
    driver.paste("[Thanatos, Test]");
    driver.settle();
    driver.click(at(436.0, 660.0), none);
    driver.screenshot("fighters-empty");

    // The first tube, which shows the fighters in the item browser; the bay stays open for that.
    driver.click(at(475.0, 515.0), none);
    driver.search("templar ii");
    driver.double_click(FIRST_ROW);
    driver.move_to(elsewhere, false);
    driver.settle();
    driver.screenshot("fighters-launched");
    assert_eq!(squadron(&mut driver, 0), Some(6));

    // Over the second tube, and then into it.
    let second = at(563.0, 474.0);
    driver.drag(FIRST_ROW, second);
    driver.settle();
    driver.screenshot("fighters-preview");
    assert_eq!(squadron(&mut driver, 1), None);
    driver.drop(second);
    assert_eq!(squadron(&mut driver, 1), Some(6));

    // The - of the first tube.
    driver.click(at(465.0, 535.0), none);
    assert_eq!(squadron(&mut driver, 0), Some(5));
    driver.drag(second, at(651.0, 474.0));
    driver.drop(at(651.0, 474.0));
    assert_eq!((squadron(&mut driver, 1), squadron(&mut driver, 2)), (None, Some(6)));
    driver.move_to(at(475.0, 474.0), false);
    driver.settle();
    driver.screenshot("fighters-resized");

    driver.press(at(475.0, 474.0), MouseButton::Right, none, 1);
    driver.screenshot("fighters-menu");
    driver.click(at(520.0, 490.0), none);
    assert_eq!(squadron(&mut driver, 0), None);
    driver.settle();
    driver.screenshot("fighters-unloaded");

    // From the row in the bay back into the first tube.
    let (row, first) = (at(525.0, 570.0), at(475.0, 474.0));
    driver.drag(row, first);
    driver.drop(first);
    assert_eq!(squadron(&mut driver, 0), Some(5));

    // With the copy key, the squadron is in the bay as well.
    let stored = |driver: &mut Driver| {
        let (shared, _) = driver.parts();
        driver.cx.update(|cx| {
            let items = &shared.session.read(cx).simulation().unwrap().fit().items;
            items.iter().filter(|item| item.slot == Slot::FighterBay).map(|item| item.quantity).sum::<u32>()
        })
    };
    let before = stored(&mut driver);
    driver.drag(first, row);
    driver.release(row, MouseButton::Left, Modifiers::control(), 1);
    assert_eq!((squadron(&mut driver, 0), stored(&mut driver)), (Some(5), before + 5));

    driver.key("escape");
    driver.screenshot("fighters-closed");
    // Manage, in the statistics, opens the bay again: its first tube is there to be emptied.
    driver.click(at(1328.0, TOP + 525.0), none);
    driver.move_to(elsewhere, false);
    driver.settle();
    driver.screenshot("fighters-manage");
    driver.click(at(505.0, 441.0), none);
    assert_eq!(squadron(&mut driver, 0), None);

    // What is in the cargo previews on hover, and a double click fits it.
    driver.key("escape");
    driver.paste("[Thanatos, Test]\n\nDrone Damage Amplifier II x1");
    driver.settle();
    driver.click(at(436.0, 586.0), none);
    let row = at(620.0, 496.0);
    driver.move_to(row, false);
    driver.settle();
    driver.screenshot("fighters-cargo");
    assert_eq!(driver.type_in(Slot::Low(0)), None);
    driver.press(row, MouseButton::Right, none, 1);
    driver.screenshot("fighters-cargo-menu");
    driver.key("escape");
    driver.double_click(row);
    assert_eq!(driver.type_in(Slot::Low(0)).as_deref(), Some("Drone Damage Amplifier II"));
}

#[test]
fn prices_the_fit() {
    let rifter = 587;
    let clients = Arc::new(Fake {
        market: Some(Arc::new(HashMap::from([(rifter, 400_000.0)]))),
        zkillboard: Some(1_000_000.0),
        ..Fake::default()
    });
    let mut driver = Driver::online("prices", clients.clone());
    driver.settle();
    driver.paste(RIFTER);
    driver.settle();
    let (shared, _) = driver.parts();
    let price = driver.cx.update(|cx| shared.prices.read(cx).fit().map(|price| (price.value, price.items.clone())));
    let (value, items) = price.expect("the fit has no price");
    let others: u32 = items.iter().filter(|item| item.type_id != rifter).map(|item| item.quantity).sum();
    assert_eq!(value, 400_000.0 + 1_000_000.0 * f64::from(others));

    let mut asked = clients.asked.lock().unwrap().clone();
    let count = asked.len();
    asked.sort_unstable();
    asked.dedup();
    assert_eq!((asked.len(), count), (items.len() - 1, items.len() - 1));

    driver.screenshot("app-price");
    driver.move_to(point(px(1330.0), px(HEIGHT + 659.0)), false);
    driver.screenshot("app-price-list");
}

#[test]
fn opens_the_fit_of_a_killmail_link() {
    let killmail = r#"{"killmail_id": 1, "victim": {"ship_type_id": 587, "items": []}}"#;
    let mut driver = Driver::online("killmail", Arc::new(Fake { killmail: Some(killmail), ..Fake::default() }));
    driver.settle();
    driver.paste("https://eveship.fit/?fit=killmail:1/ab");
    driver.settle();
    assert_eq!(driver.ship(), Some(587));
    let (shared, _) = driver.parts();
    assert!(!driver.cx.update(|cx| shared.overlays.read(cx).has_dialog()));
}

#[test]
fn says_why_a_killmail_link_cannot_be_opened() {
    let mut driver = Driver::start("no-killmail");
    driver.settle();
    driver.paste("killmail:1/ab");
    let (shared, _) = driver.parts();
    assert!(driver.cx.update(|cx| shared.overlays.read(cx).has_dialog()));
    driver.screenshot("app-killmail-error");
    assert_eq!(driver.ship(), None);
}

#[test]
fn mutates_a_module_and_a_drone() {
    let mut driver = Driver::start("mutate");
    driver.settle();
    let none = Modifiers::default();
    let at = |x: f32, y: f32| point(px(x), px(HEIGHT + y));
    driver.paste("[Drake, Test]\nLarge Shield Extender II");
    driver.settle();
    let slot = at(947.0, 172.0);
    driver.press(slot, MouseButton::Right, none, 1);
    driver.screenshot("mutate-menu");
    driver.click(at(997.0, 227.0), none);
    driver.settle();
    driver.screenshot("mutate-module");
    assert_eq!(driver.type_in(Slot::Medium(0)).as_deref(), Some("Large Abyssal Shield Extender"));

    let (shared, layout) = driver.parts();
    let history = |driver: &mut Driver| driver.cx.update(|cx| shared.session.read(cx).history().len());
    let before = history(&mut driver);
    // The bonus to the shield, previewed while it moves.
    driver.drag(at(678.0, 372.0), at(740.0, 372.0));
    assert!(driver.cx.update(|cx| shared.session.read(cx).is_preview()));
    assert_eq!(history(&mut driver), before);
    driver.drop(at(740.0, 372.0));
    assert_eq!(history(&mut driver), before + 1);
    driver.settle();
    driver.screenshot("mutate-slid");
    let rolled = driver.cx.update(|cx| {
        let simulation = shared.session.read(cx).simulation()?;
        let item = simulation.fit().items.iter().find(|item| item.slot == Slot::Medium(0))?;
        Some(item.mutation.as_ref()?.attributes.values().all(|value| value.is_finite()))
    });
    assert_eq!(rolled, Some(true));

    driver.click(at(661.0, 289.0), none);
    driver.screenshot("mutate-picker");
    driver.key("down");
    driver.key("down");
    driver.screenshot("mutate-picker-down");
    driver.key("escape");
    driver.click(at(569.0, 248.0), none);
    driver.screenshot("mutate-import");
    driver.key("escape");
    assert!(!driver.cx.update(|cx| layout.read(cx).mutating()));

    // A copy of it, dragged with the copy key, rolls the same.
    let extenders = |driver: &mut Driver| {
        driver.cx.update(|cx| {
            let items = &shared.session.read(cx).simulation().unwrap().fit().items;
            let mut extenders: Vec<_> = items
                .iter()
                .map(|item| (item.slot, item.mutation.as_ref().map(|one| one.attributes.clone())))
                .collect();
            extenders.sort_by_key(|(slot, _)| *slot != Slot::Cargo);
            extenders
        })
    };
    let cargo = at(436.0, 624.0);
    driver.drag(slot, cargo);
    driver.release(cargo, MouseButton::Left, Modifiers::control(), 1);
    driver.settle();
    driver.screenshot("mutate-copied");
    let copied = extenders(&mut driver);
    assert_eq!(copied.iter().map(|(slot, _)| *slot).collect::<Vec<_>>(), [Slot::Cargo, Slot::Medium(0)]);
    assert!(copied[0].1.is_some() && copied[0].1 == copied[1].1);

    driver.paste("[Vexor, Drones]\n\n\n\n\n\nHammerhead II x7\n");
    driver.settle();
    driver.click(at(449.0, 661.0), none);
    driver.press(at(606.0, 545.0), MouseButton::Right, none, 1);
    driver.screenshot("mutate-bay-menu");
    driver.click(at(658.0, 565.0), none);
    driver.screenshot("mutate-drones");
    let quantities = |driver: &mut Driver| {
        driver.cx.update(|cx| {
            let items = &shared.session.read(cx).simulation().unwrap().fit().items;
            let drones = items.iter().filter(|item| item.slot == Slot::DroneBay);
            let mut quantities: Vec<_> = drones.map(|item| (item.mutation.is_some(), item.quantity)).collect();
            quantities.sort_unstable();
            quantities
        })
    };
    assert_eq!(quantities(&mut driver), [(true, 7)]);
    // Only the third drone rolls.
    driver.click(at(726.0, 391.0), none);
    driver.click(at(947.0, 343.0), none);
    driver.settle();
    driver.screenshot("mutate-drone-rolled");
    assert_eq!(quantities(&mut driver), [(true, 1), (true, 2), (true, 4)]);
    driver.click(at(970.0, 343.0), none);
    driver.screenshot("mutate-drone-more");
    driver.click(at(1018.0, 414.0), none);
    driver.settle();
    driver.screenshot("mutate-drones-set");
    assert!(driver.cx.update(|cx| layout.read(cx).mutating()));
    assert_eq!(quantities(&mut driver), [(true, 7)]);
}

#[test]
fn says_what_things_do() {
    let mut driver = Driver::start("lines");
    driver.settle();
    driver.paste(
        "[Vexor, Test]\nDamage Control II\n\nStasis Webifier II\n\n200mm AutoCannon II, Republic Fleet EMP S\n\nHammerhead II x5",
    );
    driver.settle();
    for (name, at) in [("app-tip-turret", (-136.9, -194.7)), ("app-tip-damage-control", (143.6, 189.8))] {
        let slot = driver.on_wheel(at);
        driver.move_to(slot, false);
        driver.settle();
        driver.screenshot(name);
    }
    let at = |x: f32, y: f32| point(px(x), px(HEIGHT + y));
    let elsewhere = at(1200.0, 600.0);
    driver.move_to(elsewhere, false);
    driver.click(at(436.0, 660.0), Modifiers::default());
    driver.move_to(at(520.0, 554.0), false);
    driver.screenshot("app-tip-drone");

    driver.paste("[Thanatos, Test]");
    driver.settle();
    driver.click(at(436.0, 660.0), Modifiers::default());
    driver.click(at(475.0, 515.0), Modifiers::default());
    driver.search("firbolg ii");
    driver.double_click(FIRST_ROW);
    driver.move_to(elsewhere, false);
    driver.settle();
    driver.move_to(at(475.0, 474.0), false);
    driver.settle();
    driver.screenshot("app-tip-squadron");
}

/// The type and subject of the open Show Info.
fn informing(driver: &mut Driver) -> Option<(i32, Subject)> {
    let (_, layout) = driver.parts();
    driver.cx.update(|cx| layout.read(cx).informing(cx).map(|card| (card.asked().type_id, card.asked().subject)))
}

#[test]
fn shows_info_on_things() {
    let mut driver = Driver::start("info");
    driver.settle();
    driver.paste("[Vexor, Test]\n\n\n200mm AutoCannon II, Republic Fleet EMP S");
    driver.settle();
    let at = |x: f32, y: f32| point(px(x), px(HEIGHT + y));
    let slot = driver.on_wheel((-136.9, -194.7));
    driver.move_to(slot, false);
    driver.press(slot, MouseButton::Right, Modifiers::default(), 1);
    driver.release(slot, MouseButton::Right, Modifiers::default(), 1);
    driver.screenshot("app-info-menu");
    driver.click(slot + at(50.0, 18.0), Modifiers::default());
    driver.settle();
    driver.screenshot("app-info-module");
    let gun = informing(&mut driver).unwrap();
    assert_eq!(gun.1, Subject::Item(0));

    driver.click(at(775.0, 186.0), Modifiers::default());
    driver.settle();
    driver.screenshot("app-info-variations");
    driver.move_to(at(778.0, 300.0), false);
    driver.settle();
    driver.screenshot("app-info-preview");
    driver.double_click(at(778.0, 300.0));
    driver.settle();
    driver.screenshot("app-info-swapped");
    let swapped = informing(&mut driver).unwrap().0;
    assert_ne!(swapped, gun.0);

    // Tab to a variation previews it, and Enter fits it.
    let (shared, _) = driver.parts();
    let previews = |driver: &mut Driver| driver.cx.update(|cx| shared.session.read(cx).is_preview());
    driver.move_to(at(1200.0, 600.0), false);
    driver.click(at(775.0, 186.0), Modifiers::default());
    for _ in 0..12 {
        if !previews(&mut driver) {
            driver.key("tab");
        }
    }
    driver.screenshot("app-info-keys");
    assert!(previews(&mut driver));
    driver.key("enter");
    assert_ne!(informing(&mut driver).unwrap().0, swapped);
    driver.key("escape");
    assert_eq!(informing(&mut driver), None);

    driver.click(at(427.0, 78.0), Modifiers::default());
    driver.settle();
    driver.screenshot("app-info-hull");
    assert_eq!(informing(&mut driver).map(|(_, subject)| subject), Some(Subject::Hull));
    driver.click(at(1200.0, 600.0), Modifiers::default());
    assert_eq!(informing(&mut driver), None);

    driver.show(Listing::Modules);
    driver.search("damage control ii");
    driver.click(point(px(393.0), FIRST_ROW.y), Modifiers::default());
    driver.settle();
    driver.screenshot("app-info-browser");
    assert_eq!(informing(&mut driver).map(|(_, subject)| subject), Some(Subject::Type));
}

#[test]
fn tells_the_bonuses_of_a_ship() {
    let mut driver = Driver::start("bonuses");
    driver.settle();
    driver.search("loki");
    driver.click(FIRST_ROW, Modifiers::default());
    driver.click(below(1.0), Modifiers::default());
    driver.move_to(point(px(84.0), below(2.0).y), false);
    driver.screenshot("app-bonuses-hull");
    // They are higher than a tooltip gets, and the wheel over the hull goes through them.
    driver.scroll(point(px(84.0), below(2.0).y), -1000.0);
    driver.screenshot("app-bonuses-scrolled");

    driver.paste("[Rifter, Test]");
    driver.settle();
    driver.move_to(point(px(427.0), px(HEIGHT + 78.0)), false);
    driver.screenshot("app-bonuses-fit");
}

#[test]
fn picks_and_makes_damage_profiles() {
    let mut driver = Driver::start("profiles");
    driver.settle();
    driver.paste(RIFTER);
    driver.settle();
    driver.screenshot("app-profile-uniform");
    let none = Modifiers::default();
    let at = |x: f32, y: f32| point(px(x), px(HEIGHT + y));
    let picker = at(1260.0, TOP + 155.0);
    driver.click(picker, none);
    driver.screenshot("app-profile-menu");
    driver.click(at(1200.0, TOP + 211.0), none);
    driver.screenshot("app-profile-new");

    let (shared, _) = driver.parts();
    let ehp = |driver: &mut Driver| driver.cx.update(|cx| shared.session.read(cx).shown().unwrap().ship("ehp"));
    let uniform = ehp(&mut driver);
    driver.paste("EM only");
    // A dialog is in the middle of the whole window.
    driver.click(at(585.0, 371.0 - HEIGHT / 2.0), none);
    driver.key("ctrl-a");
    driver.paste("900");
    driver.screenshot("app-profile-filled");
    driver.key("enter");
    let em = ehp(&mut driver);
    assert!(em != uniform);
    driver.screenshot("app-profile-picked");

    // Another fit is under it too.
    driver.cx.update(|cx| shared.session.update(cx, |session, cx| session.open(fitting::empty_fit(587), cx)));
    driver.draw();
    let hull = ehp(&mut driver);
    let profiles = |driver: &mut Driver| {
        driver.cx.update(|cx| {
            let profiles = shared.session.read(cx).profiles();
            (profiles.list().len(), profiles.current().map(|one| one.name.clone()))
        })
    };
    assert_eq!(profiles(&mut driver), (1, Some("EM only".to_owned())));

    driver.click(picker, none);
    driver.screenshot("app-profile-menu-custom");
    driver.click(at(1200.0, TOP + 180.0), none);
    assert!(ehp(&mut driver) != hull);
    assert_eq!(profiles(&mut driver), (1, None));

    // The pencil of the only one of them.
    driver.click(picker, none);
    driver.click(at(1280.0, TOP + 206.0), none);
    driver.screenshot("app-profile-edit");
    driver.key("end");
    driver.paste(" 2");
    driver.key("enter");
    assert_eq!(profiles(&mut driver), (1, None));
    let renamed = driver.cx.update(|cx| shared.session.read(cx).profiles().list()[0].name.clone());
    assert_eq!(renamed, "EM only 2");
}

#[test]
fn works_the_window_with_the_keys() {
    let mut driver = Driver::start("keys");
    driver.settle();
    driver.paste("[Vexor, Test]\n\n\n200mm AutoCannon II, Republic Fleet EMP S\n\nDrone Damage Amplifier II x1");
    driver.settle();
    let none = Modifiers::default();
    let at = |x: f32, y: f32| point(px(x), px(HEIGHT + y));

    // A slot which was pressed has the keys: Enter and Space press it again.
    let gun = Slot::High(0);
    let slot = driver.on_wheel((-136.9, -194.7));
    let first = driver.state(gun);
    driver.click(slot, none);
    let second = driver.state(gun);
    driver.key("enter");
    let third = driver.state(gun);
    assert!(first != second && second != third);
    driver.key("space");
    assert!(driver.state(gun) != third);
    // With Shift, a step back.
    for key in ["shift-enter", "shift-space"] {
        let at = driver.state(gun);
        driver.key("enter");
        driver.key(key);
        assert_eq!(driver.state(gun), at);
    }

    // Tab moves on, and Shift+Tab back.
    let before = driver.state(gun);
    driver.key("tab");
    driver.screenshot("keys-next");
    driver.key("shift-tab");
    driver.screenshot("keys-slot");
    driver.key("enter");
    assert!(driver.state(gun) != before);
    // The next one is the first of its actions, which takes the charge out.
    let charge = |driver: &mut Driver| {
        let (shared, _) = driver.parts();
        driver.cx.update(|cx| shared.session.read(cx).simulation().unwrap().content(gun)?.charge)
    };
    assert!(charge(&mut driver).is_some());
    driver.key("tab");
    driver.key("enter");
    assert_eq!(charge(&mut driver), None);

    // A menu is walked with the arrows.
    driver.press(slot, MouseButton::Right, none, 1);
    driver.key("up");
    driver.key("down");
    driver.screenshot("keys-menu");
    driver.key("escape");

    // The count of a row in the bay.
    let count = |driver: &mut Driver| {
        let (shared, _) = driver.parts();
        driver.cx.update(|cx| {
            let items = &shared.session.read(cx).simulation().unwrap().fit().items;
            items.iter().filter(|item| item.slot == Slot::Cargo).map(|item| item.quantity).sum::<u32>()
        })
    };
    driver.click(at(436.0, 624.0), none);
    driver.screenshot("keys-bay");
    driver.click(COUNT, none);
    driver.key("up");
    driver.screenshot("keys-up");
    assert_eq!(count(&mut driver), 2);
    driver.key("up");
    driver.key("down");
    assert_eq!(count(&mut driver), 2);
    driver.key("ctrl-a");
    driver.paste("7");
    driver.screenshot("keys-count");
    driver.key("enter");
    assert_eq!(count(&mut driver), 7);
    // Escape takes back what is typed, and only then closes the bay.
    driver.key("ctrl-a");
    driver.paste("9");
    driver.key("escape");
    assert_eq!(count(&mut driver), 7);
    driver.screenshot("keys-count-reverted");
    driver.key("escape");
    driver.screenshot("keys-bay-closed");

    // Pasting works wherever the keys are.
    driver.key("tab");
    driver.paste(RIFTER);
    driver.settle();
    assert_eq!(driver.ship(), Some(587));

    // A dialog keeps the keys, and its button closes it.
    driver.paste("killmail:1/ab");
    let (shared, _) = driver.parts();
    let asks = |driver: &mut Driver| driver.cx.update(|cx| shared.overlays.read(cx).has_dialog());
    assert!(asks(&mut driver));
    driver.key("tab");
    driver.key("tab");
    driver.key("shift-tab");
    driver.screenshot("keys-dialog");
    driver.key("enter");
    assert!(!asks(&mut driver));
}

#[test]
fn fits_mutated_from_the_item_browser() {
    let mut driver = Driver::start("fit-mutated");
    driver.settle();
    driver.paste("[Vexor, Test]");
    driver.settle();
    let (shared, layout) = driver.parts();
    for (listing, name) in [(Listing::Modules, "large shield extender ii"), (Listing::Modules, "hammerhead ii")] {
        driver.show(listing);
        driver.search(name);
        driver.press(FIRST_ROW, MouseButton::Right, Modifiers::default(), 1);
        driver.screenshot("fit-mutated-menu");
        // The last of the menu.
        driver.key("up");
        driver.key("enter");
        driver.settle();
        driver.screenshot(&format!("fit-mutated-{name}"));
        assert!(driver.cx.update(|cx| layout.read(cx).mutating()));
        driver.key("escape");
    }
    let mutated = driver.cx.update(|cx| {
        let items = &shared.session.read(cx).simulation().unwrap().fit().items;
        let mut slots: Vec<_> = items.iter().filter(|item| item.mutation.is_some()).map(|item| item.slot).collect();
        slots.sort_by_key(|&slot| slot != Slot::DroneBay);
        slots
    });
    assert_eq!(mutated, [Slot::DroneBay, Slot::Medium(0)]);
}

#[test]
fn removes_rows_of_a_bay_one_after_the_other() {
    let mut driver = Driver::start("remove-rows");
    driver.settle();
    driver.paste("[Vexor, Test]\n\nDrone Damage Amplifier II x1\nDamage Control II x1\nStasis Webifier II x1");
    driver.settle();
    driver.click(point(px(436.0), px(HEIGHT + 624.0)), Modifiers::default());
    driver.screenshot("remove-rows");
    let (shared, _) = driver.parts();
    let rows = |driver: &mut Driver| {
        driver.cx.update(|cx| shared.session.read(cx).simulation().unwrap().stacks(Slot::Cargo).len())
    };
    // The last row, so the keys go back to the one before.
    driver.click(point(px(771.0), px(HEIGHT + 535.0)), Modifiers::default());
    assert_eq!(rows(&mut driver), 2);
    driver.key("enter");
    driver.screenshot("remove-rows-left");
    assert_eq!(rows(&mut driver), 1);
    driver.key("enter");
    assert_eq!(rows(&mut driver), 0);
    // Which closed the bay: its button has the keys, and opens it again.
    driver.screenshot("remove-rows-closed");
    driver.key("enter");
    driver.screenshot("remove-rows-again");
}

/// Implants, boosters, drones, cargo and modules that need charges.
const FULL: &str = "[Vexor, Full]
Drone Damage Amplifier II
Damage Control II

10MN Afterburner II
Stasis Webifier II

200mm AutoCannon II, Republic Fleet EMP S


Hammerhead II x5

High-grade Snake Alpha
Inherent Implants 'Squire' Capacitor Management EM-801
Standard Blue Pill Booster

Damage Control II x1";

#[test]
fn lays_out_every_size() {
    let none = Modifiers::default();
    for size in [root::SIZE, (1835.0, 690.0), (1373.0, 955.0), (1000.0, 600.0), (2560.0, 1300.0)] {
        let name = |what: &str| format!("layout-{}x{}{what}", size.0, size.1);
        let mut driver = Driver::sized("layout", size);
        driver.settle();
        driver.paste(FULL);
        driver.settle();
        driver.screenshot(&name(""));

        let gun = driver.on_wheel((-136.9, -194.7));
        let before = driver.state(Slot::High(0));
        driver.click(gun, none);
        assert_ne!(driver.state(Slot::High(0)), before);

        // The first implant, and the action that takes it out.
        let implant = driver.in_centre((28.8, 348.3));
        driver.move_to(implant, false);
        driver.settle();
        driver.screenshot(&name("-implant"));
        assert!(driver.type_in(Slot::Implant(1)).is_some());
        let unfit = driver.in_centre((55.1, 345.6));
        driver.click(unfit, none);
        assert_eq!(driver.type_in(Slot::Implant(1)), None);

        // And back from the browser.
        driver.show(Listing::Implants);
        driver.search("high-grade snake alpha");
        let group = driver.in_browser(FIRST_ROW);
        driver.click(group, none);
        let row = driver.in_browser(below(1.0));
        driver.drag(row, implant);
        driver.drop(implant);
        assert_eq!(driver.type_in(Slot::Implant(1)).as_deref(), Some("High-grade Snake Alpha"));

        // From the browser onto a slot and onto a bay.
        driver.show(Listing::Modules);
        driver.search("overdrive injector system ii");
        let row = driver.in_browser(FIRST_ROW);
        let low = driver.on_wheel((143.6, 189.8));
        driver.drag(row, low);
        driver.drop(low);
        assert_eq!(driver.type_in(Slot::Low(0)).as_deref(), Some("Overdrive Injector System II"));
        let bay = driver.in_centre((28.0, 624.0));
        driver.click(bay, none);
        driver.settle();
        driver.screenshot(&name("-bay"));
        driver.drag(row, bay);
        driver.drop(bay);
        driver.key("escape");
        driver.key("escape");

        // A headless window keeps its size, as a maximized one does: the centre takes the room.
        for (what, tabs) in [
            ("-no-browser", &[BROWSER_TAB][..]),
            ("-no-statistics", &[BROWSER_TAB, STATISTICS_TAB]),
            ("-neither", &[BROWSER_TAB]),
        ] {
            for &tab in tabs {
                let tab = driver.in_centre(tab);
                driver.click(tab, none);
            }
            driver.settle();
            driver.screenshot(&name(what));
        }
    }
}

#[test]
fn scrolls_statistics_that_do_not_fit() {
    // The panels scale with the width, so they only run out of height when the window is low for it.
    for (width, height) in [(1000.0, 627.0), (1380.0, 536.0)] {
        // With a price, which stays where it is.
        let cache = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/eve-data");
        let market = Some(Arc::new(HashMap::new()));
        let clients = Arc::new(Fake { market, zkillboard: Some(1_000_000.0), ..Default::default() });
        let mut driver = Driver::open("scrolls", cache, clients, (width, height));
        driver.settle();
        for ship in ["Thanatos", "Astrahus"] {
            driver.paste(&format!("[{ship}, Test]"));
            driver.settle();
            let name = format!("layout-statistics-{ship}-{width}x{height}");
            let top = driver.screenshot(&name);
            let panel = driver.arrangement().panel;
            let over = point(px(width - 140.0 * panel), px(300.0 + HEIGHT * panel));
            driver.move_to(over, false);
            driver.scroll(over, -2000.0);
            driver.settle();
            let end = driver.screenshot(&format!("{name}-scrolled"));
            let x = (2.0 * (width - 280.0 * panel)) as u32;
            let part = |shot: &image::RgbaImage, y, height| {
                image::imageops::crop_imm(shot, x, y, shot.width() - x, height).to_image()
            };
            let all = 2 * height as u32;
            assert_eq!(part(&top, 0, all) != part(&end, 0, all), height == 536.0, "{ship} at {width}x{height}");
            // The price stays below what scrolls.
            assert!(part(&top, all - 50, 50) == part(&end, all - 50, 50));
        }
    }
}

#[test]
fn opens_the_fit_on_the_website() {
    let clients = Arc::new(Fake::default());
    let mut driver = Driver::online("website", clients.clone());
    driver.settle();
    let button = point(px(262.0), px(HEIGHT + 662.0));
    driver.click(button, Modifiers::default());
    assert!(clients.browsed.lock().unwrap().is_empty());

    driver.paste(RIFTER);
    driver.settle();
    driver.click(button, Modifiers::default());
    let shot = driver.screenshot("website-button");
    // The copy and website buttons, and how bright the lightest of their icons is.
    let buttons = image::imageops::crop_imm(&shot, 392, 2 * HEIGHT as u32 + 1298, 160, 66).to_image();
    enlarged("fix-7-2x", &buttons, 6);
    let halved = image::imageops::resize(&buttons, 80, 33, image::imageops::FilterType::Triangle);
    enlarged("fix-7-1x", &halved, 12);
    let icon = image::imageops::crop_imm(&buttons, 116, 16, 32, 32).to_image();
    assert!(icon.pixels().filter(|pixel| pixel[0] > 200).count() > 80, "the globe is hard to see");
    let (shared, _) = driver.parts();
    let link = driver.cx.update(|cx| {
        let session = shared.session.read(cx);
        session.game().unwrap().to_link(session.simulation().unwrap().fit()).unwrap()
    });
    assert!(link.starts_with("https://eveship.fit/?fit=esf1:"));
    assert_eq!(*clients.browsed.lock().unwrap(), [link]);
}

#[test]
fn draws_the_capacitor_ring() {
    let mut driver = Driver::start("capacitor");
    driver.settle();
    driver.paste("[Vexor, Test]\n\n10MN Afterburner II\nLarge Shield Extender II");
    driver.settle();
    let ring =
        image::imageops::crop_imm(&driver.screenshot("fix-1-app"), 2208, 2 * HEIGHT as u32 + 94, 60, 60).to_image();
    enlarged("fix-1-ring", &ring, 8);
    // The cells are small and separate, so most of the ring shows what is behind it.
    let behind = *ring.get_pixel(0, 0);
    let drawn = ring.pixels().filter(|pixel| pixel.0[0].abs_diff(behind.0[0]) > 90).count();
    assert!((300..1300).contains(&drawn), "{drawn} pixels of the ring are lit");
}

/// Saves a part of a screenshot large enough to look at.
fn enlarged(name: &str, part: &image::RgbaImage, times: u32) {
    if let Ok(dir) = std::env::var("SCREENSHOTS") {
        let (width, height) = part.dimensions();
        let large = image::imageops::resize(part, width * times, height * times, image::imageops::FilterType::Nearest);
        large.save(Path::new(&dir).join(format!("{name}.png"))).unwrap();
    }
}

#[test]
fn keeps_the_buttons_of_a_slot_on_the_way_to_them() {
    let mut driver = Driver::start("slot-buttons");
    driver.settle();
    let none = Modifiers::default();
    let fit = "[Vexor, Test]\n\n\n200mm AutoCannon II, Republic Fleet EMP S\n\nHigh-grade Snake Alpha\nStandard Blue Pill Booster";
    let gun = Slot::High(0);
    let (shared, _) = driver.parts();
    let charge =
        |driver: &mut Driver| driver.cx.update(|cx| shared.session.read(cx).simulation().unwrap().content(gun)?.charge);

    // In EVE's pixels from the middle of the wheel: along the radius of the gun, and to its side.
    let beside = |radius: f32, across: f32| {
        let (sin, cos) = (-35.1f32).to_radians().sin_cos();
        (radius * sin + across * cos, -radius * cos + across * sin)
    };
    // The charge's two, then unfit, show info and power, inward from the slot; the module's icon is between.
    for place in [0, 1, 3, 4, 5] {
        for across in [0.0, 16.0, -16.0] {
            driver.paste(fit);
            driver.settle();
            let before = driver.state(gun);
            let radius = 205.5 - place as f32 * 16.5;
            let (x, y) = beside(radius, 0.0);
            let button = driver.on_wheel((x - 7.8, y));
            let path = [beside(238.0, 0.0), beside(206.0, across), beside(radius, across)];
            let mut path: Vec<_> = path.into_iter().map(|at| driver.on_wheel(at)).collect();
            path.push(button);
            driver.glide(&path);
            if place == 5 && across == 16.0 {
                driver.screenshot("fix-2-wheel");
            }
            driver.click(button, none);
            match place {
                0 => assert_eq!(charge(&mut driver), None, "{across}"),
                1 | 4 => assert!(informing(&mut driver).is_some(), "button {place}, {across} aside"),
                3 => assert_eq!(driver.type_in(gun), None, "{across}"),
                _ => assert_ne!(driver.state(gun), before, "{across}"),
            }
            driver.key("escape");
        }
    }

    // The first implant and booster, on their tracks; the angle of each, and the buttons inward from it.
    for (angle, slot) in [(-96.0f32, Slot::Implant(1)), (96.0, Slot::Booster(1))] {
        for (inward, unfits) in [(28.5, true), (43.5, false)] {
            for across in [0.0, 14.0, -14.0] {
                driver.paste(fit);
                driver.settle();
                let beside = |driver: &mut Driver, inward: f32, across: f32| {
                    let ((sin, cos), radius) = (angle.to_radians().sin_cos(), 319.0 - inward);
                    driver.in_centre((346.0 + radius * sin + across * cos, 315.0 - radius * cos + across * sin))
                };
                // At the edge of the disc of the button.
                let button = beside(&mut driver, inward, 8.0);
                let path = [
                    beside(&mut driver, 0.0, 0.0),
                    beside(&mut driver, 17.0, across),
                    beside(&mut driver, inward, across),
                    button,
                ];
                driver.glide(&path);
                if !unfits && across == 14.0 {
                    driver.screenshot(&format!("fix-2-augmentation{angle}"));
                }
                driver.click(button, none);
                if unfits {
                    assert_eq!(driver.type_in(slot), None, "{slot:?} {across}");
                } else {
                    assert!(informing(&mut driver).is_some(), "{slot:?} {across}");
                }
                driver.key("escape");
            }
        }
    }

    // The buttons of a service module stack up from its slot.
    for button in 0..3 {
        driver.paste("[Astrahus, Test]\nStandup Cloning Center I");
        driver.settle();
        let service = Slot::Service(0);
        let before = driver.state(service);
        let edge = point(px(586.0 - 7.5), px(HEIGHT + 603.25 - button as f32 * 15.5));
        driver.glide(&[point(px(586.0), px(HEIGHT + 634.0)), edge]);
        if button == 2 {
            driver.screenshot("fix-2-service");
        }
        driver.click(edge, none);
        match button {
            0 => assert_eq!(driver.type_in(service), None),
            1 => assert!(informing(&mut driver).is_some()),
            _ => assert_ne!(driver.state(service), before),
        }
        driver.key("escape");
    }
}

#[test]
fn scrolls_the_price_list() {
    let market = Some(Arc::new(HashMap::new()));
    let clients = Arc::new(Fake { market, zkillboard: Some(1_000_000.0), ..Fake::default() });
    let cache = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/eve-data");
    let mut driver = Driver::open("price-list", cache, clients, (1380.0, 500.0));
    driver.settle();
    let cargo = [34, 35, 36, 37, 38, 39, 40, 11399, 16272, 16273, 16274, 16275, 17887, 17888, 17889, 44, 2396, 2393];
    let (shared, _) = driver.parts();
    let names: Vec<String> = driver.cx.update(|cx| {
        let game = shared.session.read(cx).game().unwrap();
        cargo.iter().map(|&id| format!("{} x1", game.type_name(id).unwrap())).collect()
    });
    driver.paste(&format!("[Vexor, Test]\n\n\n\n\n\n\n{}", names.join("\n")));
    driver.settle();
    // Over the price, at the bottom right.
    let price = point(px(1340.0), px(500.0 - 34.0));
    driver.move_to(price, false);
    let top = driver.screenshot("fix-4-list");
    // Into the list, in steps.
    let inside = point(px(1300.0), px(250.0));
    for step in 1..=20 {
        driver.move_to(price + (inside - price) * (step as f32 / 20.0), false);
    }
    assert!(driver.screenshot("fix-4-inside") == top, "the list closed on the way into it");
    driver.scroll(inside, -2000.0);
    let scrolled = driver.screenshot("fix-4-scrolled");
    assert!(scrolled != top, "the list did not scroll");
    // And back up by the scrollbar.
    let thumb = point(px(1352.5), px(250.0));
    driver.drag(thumb, thumb - point(px(0.0), px(200.0)));
    driver.drop(thumb - point(px(0.0), px(200.0)));
    driver.move_to(inside, false);
    assert!(driver.screenshot("fix-4-dragged") != scrolled, "the scrollbar does not scroll");
    driver.move_to(point(px(700.0), px(250.0)), false);
    let closed = driver.screenshot("fix-4-closed");
    driver.move_to(inside, false);
    assert!(driver.screenshot("fix-4-closed") == closed, "the list opened without its price");
}

/// The type of the charge in a slot, of the fit and of what is shown, which has the preview.
fn charges(driver: &mut Driver, slot: Slot) -> (Option<i32>, Option<i32>) {
    let (shared, _) = driver.parts();
    driver.cx.update(|cx| {
        let session = shared.session.read(cx);
        let charge = |simulation: &fitting::Simulation| simulation.content(slot)?.charge;
        (session.simulation().and_then(charge), session.shown().and_then(charge))
    })
}

#[test]
fn loads_charges_by_dragging_them_onto_modules() {
    let mut driver = Driver::start("charges");
    driver.settle();
    for loaded in [["", ""], [", Cap Booster 800", ", Republic Fleet EMP S"]] {
        let fit = format!(
            "[Vexor, Test]\n\nMedium Capacitor Booster II{}\n\n200mm AutoCannon II{}\n\n\n\nFusion S x100\nCap Booster 400 x10",
            loaded[0], loaded[1]
        );
        let targets = [
            ("Cap Booster 400", 11287, Slot::Medium(0), (192.5, -139.9)),
            ("Fusion S", 183, Slot::High(0), (-136.9, -194.7)),
        ];
        for (row, (name, charge, slot, at)) in targets.into_iter().enumerate() {
            for from_cargo in [true, false] {
                for onto_hull in [false, true] {
                    driver.paste(&fit);
                    driver.settle();
                    if from_cargo {
                        let cargo = point(px(436.0), px(HEIGHT + 624.0));
                        driver.click(cargo, Modifiers::default());
                    } else {
                        driver.show(Listing::Charges);
                        driver.search(&name.to_lowercase());
                    }
                    driver.settle();
                    let from = if from_cargo {
                        point(px(512.0), px(HEIGHT + 503.0 + 32.0 * row as f32))
                    } else {
                        driver.in_browser(FIRST_ROW)
                    };
                    let to = driver.on_wheel(if onto_hull { (40.0, -60.0) } else { at });
                    let case = format!("{name}, cargo {from_cargo}, hull {onto_hull}, loaded {loaded:?}");
                    let before = charges(&mut driver, slot).0;
                    driver.drag(from, to);
                    driver.settle();
                    assert_eq!(charges(&mut driver, slot), (before, Some(charge)), "preview of {case}");
                    driver.drop(to);
                    driver.settle();
                    assert_eq!(charges(&mut driver, slot).0, Some(charge), "{case}");
                    if from_cargo {
                        let cargo = point(px(436.0), px(HEIGHT + 624.0));
                        driver.click(cargo, Modifiers::default());
                    }
                }
            }
        }
    }
}

#[test]
fn keeps_offense_in_two_columns() {
    let mut driver = Driver::start("offense");
    driver.settle();
    let guns = "200mm AutoCannon II, Republic Fleet EMP S\n";
    for (name, fit) in [
        ("fix-5-none", "[Rifter, Test]".to_owned()),
        ("fix-5-guns", format!("[Rifter, Test]\n\n\n\n{}", guns.repeat(3))),
        (
            "fix-5-long",
            format!("[Rifter, Test]\n\n\n\n{}", "1400mm Howitzer Artillery II, Republic Fleet EMP L\n".repeat(8)),
        ),
    ] {
        driver.paste(&fit);
        driver.settle();
        let shot = driver.screenshot("fix-5-app");
        let part = image::imageops::crop_imm(&shot, 2180, 2 * HEIGHT as u32 + 200, 580, 140).to_image();
        enlarged(name, &part, 2);
        if name == "fix-5-none" {
            // The icon of the alpha strike, at the start of the second column.
            let icon = image::imageops::crop_imm(&shot, 2485, 2 * HEIGHT as u32 + 255, 30, 30).to_image();
            assert!(icon.pixels().any(|pixel| pixel[0] > 150), "the columns are not equal");
        }
    }
}

#[test]
fn switches_between_picture_and_hologram_without_a_jump() {
    let mut driver = Driver::start("switches");
    driver.settle();
    driver.paste(RIFTER);
    driver.settle();
    // The middle of the wheel, clear of the slots and of the switch.
    let (from, to) = (driver.on_wheel((-130.0, -130.0)), driver.on_wheel((130.0, 130.0)));
    let hull = |driver: &mut Driver, name: &str| {
        driver.settle();
        let shot = driver.screenshot("fix-6-app");
        let at = |pixel: Pixels| (f32::from(pixel) * 2.0) as u32;
        let (width, height) = (at(to.x - from.x), at(to.y - from.y));
        let part = image::imageops::crop_imm(&shot, at(from.x), at(from.y), width, height).to_image();
        enlarged(name, &part, 1);
        part
    };
    // How much two of them differ, on average per channel.
    let apart = |a: &image::RgbaImage, b: &image::RgbaImage| {
        let total: u64 = a.iter().zip(b.iter()).map(|(a, b)| u64::from(a.abs_diff(*b))).sum();
        total as f32 / a.len() as f32
    };

    let (start, end) = (driver.on_wheel((0.0, 0.0)), driver.on_wheel((100.0, 30.0)));
    driver.drag(start, end);
    driver.drop(end);
    driver.scroll(end, 200.0);
    let rotated = hull(&mut driver, "fix-6-rotated");

    let picture = driver.on_wheel((-16.0, 180.0));
    driver.click(picture, Modifiers::default());
    let picture = hull(&mut driver, "fix-6-picture");

    let hologram = driver.on_wheel((16.0, 180.0));
    driver.click(hologram, Modifiers::default());
    let hologram = hull(&mut driver, "fix-6-hologram");

    let (kept, jumped) = (apart(&picture, &hologram), apart(&picture, &rotated));
    // The picture is scaled down, and so softer.
    assert!(kept < 6.0 && kept * 4.0 < jumped, "the hull jumps: {kept}, {jumped}");
}
