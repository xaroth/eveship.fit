//! Drives the whole app without a display. Needs a GPU, or lavapipe; downloads the data the first time.

use std::path::Path;
use std::sync::Arc;
use std::time::{Duration, Instant};

use fitting::{Rack, State};
use gpui::{
    AppContext, ClipboardItem, Entity, HeadlessAppContext, Keystroke, Modifiers, MouseButton, MouseDownEvent,
    MouseMoveEvent, MouseUpEvent, PlatformInput, WindowHandle, px, size,
};

use crate::{
    ingame::Ingame,
    root::{self, Root},
};

struct Driver {
    cx: HeadlessAppContext,
    window: WindowHandle<Root>,
}

impl Driver {
    fn start() -> Self {
        let text = Arc::new(gpui_renderer_wgpu::CosmicTextSystem::new("DejaVu Sans"));
        let mut cx = HeadlessAppContext::with_platform(text, Arc::new(()), gpui_platform::current_headless_renderer);
        let cache = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/eve-data");
        cx.update(root::bind_keys);
        let window = cx
            .open_window(size(px(1180.0), px(860.0)), |window, cx| cx.new(|cx| Root::new(cache, window, cx)))
            .unwrap();
        cx.run_until_parked();
        Self { cx, window }
    }

    fn layout(&mut self) -> Entity<Ingame> {
        self.window.update(&mut self.cx, |root, _, _| root.layout().unwrap().clone()).unwrap()
    }

    /// Until everything is drawn, some of which happens on threads GPUI does not know of.
    fn settle(&mut self) {
        let layout = self.layout();
        let start = Instant::now();
        loop {
            self.cx.run_until_parked();
            // Draws, which also moves the camera.
            self.cx.update_window(self.window.into(), |_, window, cx| window.draw(cx).clear(cx)).unwrap();
            let ready = self.cx.update(|cx| layout.read(cx).parts().1.read(cx).is_ready(cx));
            if ready {
                break;
            }
            assert!(start.elapsed() < Duration::from_secs(60), "the wheel is not drawn");
            std::thread::sleep(Duration::from_millis(5));
        }
        self.cx.run_until_parked();
    }

    fn paste(&mut self, text: &str) {
        self.cx
            .update_window(self.window.into(), |_, window, cx| {
                cx.write_to_clipboard(ClipboardItem::new_string(text.to_owned()));
                window.dispatch_keystroke(Keystroke::parse("ctrl-v").unwrap(), cx);
            })
            .unwrap();
        self.cx.run_until_parked();
    }

    fn press(&mut self, at: (f32, f32), modifiers: Modifiers) {
        let layout = self.layout();
        self.cx
            .update_window(self.window.into(), |_, window, cx| {
                let position = layout.read(cx).parts().1.read(cx).position(at);
                let event = MouseDownEvent {
                    button: MouseButton::Left,
                    position,
                    modifiers,
                    click_count: 1,
                    ..Default::default()
                };
                window.dispatch_event(PlatformInput::MouseDown(event), cx);
            })
            .unwrap();
    }

    fn release(&mut self, at: (f32, f32)) {
        let layout = self.layout();
        self.cx
            .update_window(self.window.into(), |_, window, cx| {
                let position = layout.read(cx).parts().1.read(cx).position(at);
                let event = MouseUpEvent { button: MouseButton::Left, position, click_count: 1, ..Default::default() };
                window.dispatch_event(PlatformInput::MouseUp(event), cx);
            })
            .unwrap();
    }

    fn drag(&mut self, to: (f32, f32)) {
        let layout = self.layout();
        self.cx
            .update_window(self.window.into(), |_, window, cx| {
                let position = layout.read(cx).parts().1.read(cx).position(to);
                let pressed_button = Some(MouseButton::Left);
                let event = MouseMoveEvent { position, pressed_button, ..Default::default() };
                window.dispatch_event(PlatformInput::MouseMove(event), cx);
            })
            .unwrap();
    }

    fn first_high_slot(&mut self) -> State {
        let layout = self.layout();
        self.cx.update(|cx| {
            let session = layout.read(cx).parts().0.read(cx);
            session.simulation().unwrap().slot(Rack::High, 0).unwrap().state
        })
    }

    fn rotates(&mut self) -> bool {
        let layout = self.layout();
        self.cx.update(|cx| layout.read(cx).parts().1.read(cx).rotates(cx))
    }

    fn screenshot(&mut self, name: &str) -> image::RgbaImage {
        let shot = self.cx.capture_screenshot(self.window.into()).unwrap();
        if let Ok(dir) = std::env::var("SCREENSHOTS") {
            shot.save(Path::new(&dir).join(format!("{name}.png"))).unwrap();
        }
        shot
    }
}

#[test]
fn shows_a_fit_and_follows_the_mouse() {
    let mut driver = Driver::start();
    driver.screenshot("app-empty");
    driver.paste(include_str!("../../fitting/tests/rifter.eft"));
    driver.settle();
    let opened = driver.screenshot("app-rifter");

    // The first of the high slots, at -35.1 degrees.
    let slot = (-136.9, -194.7);
    assert_eq!(driver.first_high_slot(), State::Active);
    driver.press(slot, Modifiers::default());
    assert_eq!(driver.first_high_slot(), State::Overload);
    driver.press(slot, Modifiers::shift());
    assert_eq!(driver.first_high_slot(), State::Active);
    driver.settle();
    assert!(driver.screenshot("app-again") == opened, "the fit is the same as before, and does not look it");

    driver.press((0.0, 0.0), Modifiers::default());
    driver.drag((100.0, 30.0));
    driver.release((100.0, 30.0));
    driver.settle();
    let rotated = driver.screenshot("app-rotated");
    assert!(rotated != opened, "the hull did not rotate");

    let picture = (-16.0, 180.0);
    driver.press(picture, Modifiers::default());
    driver.release(picture);
    driver.settle();
    assert!(!driver.rotates(), "the picture of the hull is not shown");
    driver.screenshot("app-2d");

    driver.paste("[Svipul, Test]");
    driver.settle();
    driver.screenshot("app-svipul");
}
