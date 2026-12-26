// Without a console window next to it.
#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

mod clients;
mod damage_profiles;
mod data;
mod import;
mod ingame;
mod layout;
mod placement;
mod prices;
mod root;
mod saved;
mod session;
mod tabs;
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
        let mut first = size(px(root::SIZE.0), px(root::SIZE.1));
        if let Some(display) = cx.primary_display() {
            first = first.min(&display.visible_bounds().size);
        }
        let min = Layout::default().min_size();
        let options = WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(Bounds::centered(None, first, cx))),
            window_min_size: Some(size(px(min.0), px(min.1))),
            titlebar: Some(TitlebarOptions { title: Some("EVEShip.fit".into()), ..Default::default() }),
            app_id: Some("eveship-fit".into()),
            // Only X11 takes it from here.
            icon: image::load_from_memory(include_bytes!("../icon/icon.png"))
                .ok()
                .map(|icon| Arc::new(icon.into_rgba8())),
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
