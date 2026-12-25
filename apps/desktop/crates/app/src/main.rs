// Without a console window next to it.
#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

mod ingame;
mod root;
mod session;
#[cfg(all(test, target_os = "linux"))]
mod tests;
mod textures;
mod theme;

use gpui::{App, AppContext, Bounds, TitlebarOptions, WindowBounds, WindowOptions, px, size};

use root::Root;

fn main() {
    let cache = dirs::cache_dir().unwrap_or_else(std::env::temp_dir).join("eveship-fit");
    gpui_platform::application().run(move |cx: &mut App| {
        root::bind_keys(cx);
        cx.on_window_closed(|cx, _| {
            if cx.windows().is_empty() {
                cx.quit();
            }
        })
        .detach();
        let options = WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(Bounds::centered(None, size(px(1180.0), px(860.0)), cx))),
            window_min_size: Some(size(px(640.0), px(420.0))),
            titlebar: Some(TitlebarOptions { title: Some("EVEShip.fit".into()), ..Default::default() }),
            ..Default::default()
        };
        let opening = cx.open_window(options, move |window, cx| cx.new(|cx| Root::new(cache, window, cx)));
        cx.spawn(async move |cx| {
            if let Err(error) = opening.await {
                eprintln!("Cannot open a window: {error:#}");
                cx.update(|cx| cx.quit());
            }
        })
        .detach();
        cx.activate(true);
    });
}
