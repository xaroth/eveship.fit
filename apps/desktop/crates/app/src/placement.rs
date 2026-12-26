//! Moves and resizes the window in one step, which GPUI cannot: it only resizes.

use gpui::{App, Window, px, size};
use raw_window_handle::{HasWindowHandle, RawWindowHandle};

/// From the left of the display, in logical pixels, of what the app draws in.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Span {
    pub x: f32,
    pub width: f32,
}

/// Puts the window where `to` says, given where it is. False when it is not known to follow.
pub fn place(window: &mut Window, cx: &mut App, to: impl FnOnce(Span) -> Span + 'static) -> bool {
    let handle = HasWindowHandle::window_handle(window).map(|handle| handle.as_raw());
    match handle {
        #[cfg(windows)]
        Ok(RawWindowHandle::Win32(handle)) => {
            let scale = window.scale_factor();
            later(window, cx, move || windows::place(handle, scale, to));
        }
        #[cfg(target_os = "macos")]
        Ok(RawWindowHandle::AppKit(handle)) => later(window, cx, move || macos::place(handle, to)),
        #[cfg(any(target_os = "linux", target_os = "freebsd"))]
        Ok(RawWindowHandle::Xcb(handle)) => {
            let scale = window.scale_factor();
            later(window, cx, move || x11::place(handle, scale, to));
        }
        // Wayland has no positions.
        Ok(RawWindowHandle::Wayland(_)) => {
            let viewport = window.viewport_size();
            let x = window.bounds().origin.x.into();
            let span = to(Span { x, width: viewport.width.into() });
            window.resize(size(px(span.width), viewport.height));
        }
        // A headless window, which keeps its size.
        _ => return false,
    }
    true
}

/// Outside of an update, as the platform calls back into GPUI.
fn later(window: &Window, cx: &App, run: impl FnOnce() -> anyhow::Result<()> + 'static) {
    window
        .spawn(cx, async move |cx| {
            // The handle is gone with the window.
            if cx.update(|_, _| ()).is_ok()
                && let Err(error) = run()
            {
                eprintln!("Cannot move the window: {error:#}");
            }
        })
        .detach();
}

#[cfg(windows)]
mod windows {
    use raw_window_handle::Win32WindowHandle;
    use windows::Win32::{
        Foundation::{HWND, POINT, RECT},
        Graphics::Gdi::ClientToScreen,
        UI::WindowsAndMessaging::{GetClientRect, GetWindowRect, SWP_NOACTIVATE, SWP_NOZORDER, SetWindowPos},
    };

    use super::Span;

    pub fn place(handle: Win32WindowHandle, scale: f32, to: impl FnOnce(Span) -> Span) -> anyhow::Result<()> {
        let window = HWND(handle.hwnd.get() as *mut _);
        let (mut outer, mut inner, mut corner) = (RECT::default(), RECT::default(), POINT::default());
        // SAFETY: the window is alive, and the pointers are to locals.
        unsafe {
            GetWindowRect(window, &mut outer)?;
            GetClientRect(window, &mut inner)?;
            ClientToScreen(window, &mut corner).ok()?;
        }
        let now = Span { x: corner.x as f32 / scale, width: inner.right as f32 / scale };
        let then = to(now);
        let pixels = |logical: f32| (logical * scale).round() as i32;
        // By as much as the inside changes, so the frame stays as it is.
        let x = outer.left + pixels(then.x - now.x);
        let width = outer.right - outer.left + pixels(then.width - now.width);
        let height = outer.bottom - outer.top;
        // SAFETY: the window is alive.
        unsafe { SetWindowPos(window, None, x, outer.top, width, height, SWP_NOZORDER | SWP_NOACTIVATE)? };
        Ok(())
    }
}

#[cfg(target_os = "macos")]
mod macos {
    use anyhow::Context as _;
    use objc2_app_kit::NSView;
    use raw_window_handle::AppKitWindowHandle;

    use super::Span;

    pub fn place(handle: AppKitWindowHandle, to: impl FnOnce(Span) -> Span) -> anyhow::Result<()> {
        // SAFETY: the window is alive, and this runs on the main thread.
        let view: &NSView = unsafe { handle.ns_view.cast().as_ref() };
        let window = view.window().context("the view is in no window")?;
        let screen = window.screen().context("the window is on no screen")?.frame();
        let mut frame = window.frame();
        // There is no frame at the sides, and points are logical pixels.
        let now = Span { x: (frame.origin.x - screen.origin.x) as f32, width: frame.size.width as f32 };
        let then = to(now);
        frame.origin.x += f64::from(then.x - now.x);
        frame.size.width += f64::from(then.width - now.width);
        window.setFrame_display(frame, true);
        Ok(())
    }
}

#[cfg(any(target_os = "linux", target_os = "freebsd"))]
mod x11 {
    use raw_window_handle::XcbWindowHandle;
    use x11rb::{
        connection::Connection as _,
        protocol::xproto::{AtomEnum, ClientMessageEvent, ConfigureWindowAux, ConnectionExt as _, EventMask, Gravity},
    };

    use super::Span;

    pub fn place(handle: XcbWindowHandle, scale: f32, to: impl FnOnce(Span) -> Span) -> anyhow::Result<()> {
        // A connection of its own, as that of GPUI is not to be had.
        let (connection, _) = x11rb::connect(None)?;
        let window = handle.window.get();
        let geometry = connection.get_geometry(window)?.reply()?;
        let root = geometry.root;
        let corner = connection.translate_coordinates(window, root, 0, 0)?.reply()?;
        let now = Span { x: f32::from(corner.dst_x) / scale, width: f32::from(geometry.width) / scale };
        let then = to(now);
        let x = i32::from(corner.dst_x) + ((then.x - now.x) * scale).round() as i32;
        let width = (then.width * scale).round() as u32;

        let atom = |name: &str| anyhow::Ok(connection.intern_atom(false, name.as_bytes())?.reply()?.atom);
        let move_resize = atom("_NET_MOVERESIZE_WINDOW")?;
        let supported = connection.get_property(false, root, atom("_NET_SUPPORTED")?, AtomEnum::ATOM, 0, 1024)?;
        if supported.reply()?.value32().is_some_and(|mut atoms| atoms.any(|one| one == move_resize)) {
            // Static gravity, so the place is that of the inside and not of the frame; then x, y and width, from an
            // application. y stays, but some window managers move the window when it is left out.
            let flags = u32::from(Gravity::STATIC) | 1 << 8 | 1 << 9 | 1 << 10 | 1 << 12;
            let y = i32::from(corner.dst_y) as u32;
            let event = ClientMessageEvent::new(32, window, move_resize, [flags, x as u32, y, width, 0]);
            let to_manager = EventMask::SUBSTRUCTURE_REDIRECT | EventMask::SUBSTRUCTURE_NOTIFY;
            connection.send_event(false, root, to_manager, event)?;
        } else {
            connection.configure_window(window, &ConfigureWindowAux::new().x(x).width(width))?;
        }
        connection.flush()?;
        Ok(())
    }
}
