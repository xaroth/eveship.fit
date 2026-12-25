// Without a console window next to it.
#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

mod clients;
mod damage_profiles;
mod data;
mod import;
mod ingame;
mod layout;
mod prices;
mod root;
mod saved;
mod session;
#[cfg(all(test, target_os = "linux"))]
mod tests;
mod textures;
mod theme;
mod ui;

use std::sync::Arc;

use gpui::{App, AppContext, Bounds, TitlebarOptions, WindowBounds, WindowOptions, px, size};

use clients::Internet;
use layout::Layout;
use root::{Dirs, Root};

fn main() {
    let cache = dirs::cache_dir().unwrap_or_else(std::env::temp_dir).join("eveship-fit");
    let data = dirs::data_dir().unwrap_or_else(std::env::temp_dir).join("eveship-fit");
    gpui_platform::application().run(move |cx: &mut App| {
        root::init(cx);
        cx.on_window_closed(|cx, _| {
            if cx.windows().is_empty() {
                cx.quit();
            }
        })
        .detach();
        let options = WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(Bounds::centered(
                None,
                size(px(root::SIZE.0), px(root::SIZE.1)),
                cx,
            ))),
            window_min_size: Some(size(px(0.6 * root::SIZE.0), px(0.6 * root::SIZE.1))),
            titlebar: Some(TitlebarOptions { title: Some("EVEShip.fit".into()), ..Default::default() }),
            ..Default::default()
        };
        let opening = cx.open_window(options, move |window, cx| {
            let clients = Arc::new(Internet::default());
            cx.new(|cx| Root::new(Dirs { cache, data }, clients, Layout::default(), window, cx))
        });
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
