//! Drives the whole app without a display. Needs a GPU, or lavapipe; downloads the data the first time.

use std::path::Path;
use std::sync::Arc;
use std::time::{Duration, Instant};

use fitting::{Slot, State};
use gpui::{
    AppContext, ClipboardItem, Entity, HeadlessAppContext, Keystroke, Modifiers, MouseButton, MouseDownEvent,
    MouseMoveEvent, MouseUpEvent, Pixels, PlatformInput, Point, WindowHandle, point, px, size,
};

use crate::{
    ingame::{Ingame, browser::Listing},
    layout::{Layout, Shared},
    root::{self, Dirs, Root},
};

const RIFTER: &str = include_str!("../../fitting/tests/rifter.eft");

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
        let text = Arc::new(gpui_renderer_wgpu::CosmicTextSystem::new("DejaVu Sans"));
        let mut cx = HeadlessAppContext::with_platform(text, Arc::new(()), gpui_platform::current_headless_renderer);
        let data = std::env::temp_dir().join(format!("eveship-fit-{name}-{}", std::process::id()));
        cx.update(root::init);
        let dirs = Dirs { cache, data: data.clone() };
        let window = cx
            .open_window(size(px(root::SIZE.0), px(root::SIZE.1)), |window, cx| {
                cx.new(|cx| Root::new(dirs, Layout::default(), window, cx))
            })
            .unwrap();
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
        self.cx
            .update_window(self.window.into(), |_, window, cx| {
                window.dispatch_keystroke(key, cx);
            })
            .unwrap();
        self.draw();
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
        self.click(SEARCH, Modifiers::default());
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

const SEARCH: Point<Pixels> = Point { x: px(200.0), y: px(112.0) };
/// The first row of the list in the item browser.
const FIRST_ROW: Point<Pixels> = Point { x: px(120.0), y: px(184.0) };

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
    let wheel = |shot: &image::RgbaImage| image::imageops::crop_imm(shot, 468, 29, 572, 560).to_image();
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
    let elsewhere = point(px(1200.0), px(600.0));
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
    let service = point(px(586.0), px(634.0));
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
    let at = |x: f32, y: f32| point(px(x), px(y));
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
    driver.click(at(59.0, below(2.2).y.into()), none);
    driver.settle();
    driver.screenshot("app-fits");
}
