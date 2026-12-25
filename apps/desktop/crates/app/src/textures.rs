use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use assets::Assets;
use gpui::{App, Global, RenderImage};
use image::RgbaImage;
use image::imageops::{FilterType, resize};

const FOLDER: &str = "eveicon/system_icons/folder_16px";

/// Which image to show.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Source {
    /// By its path below `res:/ui/texture/`.
    Ui(&'static str),
    Type(i32),
    /// With the marker of its tech level or faction.
    MarkedType(i32),
    /// A folder for a group without an icon.
    MarketGroup(i32),
    MetaGroup(i32),
    Faction(i32),
    Attribute(i32),
}

/// What to do with the colours of an image, as GPUI cannot.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Paint {
    Plain,
    /// Only keeps the shape.
    Tint(u32),
    Multiply(u32),
    /// Without colour, and a bit lighter.
    Grey,
}

/// What the views draw their icons from; nothing until the data is there.
#[derive(Default)]
pub struct Current(pub Option<Arc<Textures>>);

impl Global for Current {}

/// Decoded images, to draw with on any thread.
pub struct Textures {
    assets: Arc<Assets>,
    decoded: Mutex<HashMap<PathBuf, Arc<RgbaImage>>>,
    icons: Mutex<HashMap<(Source, Paint, u32), Arc<RenderImage>>>,
}

impl Textures {
    pub fn new(assets: Arc<Assets>) -> Self {
        Self { assets, decoded: Mutex::default(), icons: Mutex::default() }
    }

    pub fn ui(&self, name: &str) -> Arc<RgbaImage> {
        self.decode(self.assets.images.ui_texture(name))
    }

    pub fn type_icon(&self, type_id: i32) -> Arc<RgbaImage> {
        self.decode(self.assets.images.type_icon(type_id))
    }

    /// Transparent when there is no such image.
    fn decode(&self, path: Option<PathBuf>) -> Arc<RgbaImage> {
        let path = path.unwrap_or_default();
        if let Some(found) = self.decoded.lock().expect("nothing panics while holding it").get(&path) {
            return found.clone();
        }
        let decoded = Arc::new(image::open(&path).map_or_else(|_| RgbaImage::new(1, 1), |image| image.to_rgba8()));
        self.decoded.lock().expect("nothing panics while holding it").insert(path, decoded.clone());
        decoded
    }

    /// An image at the size it is shown, as GPUI makes small ones out of large ones badly.
    pub fn icon(&self, source: Source, paint: Paint, pixels: u32) -> Arc<RenderImage> {
        let key = (source, paint, pixels.max(1));
        if let Some(found) = self.icons.lock().expect("nothing panics while holding it").get(&key) {
            return found.clone();
        }
        let mut icon = self.shrink(source, key.2);
        for pixel in icon.pixels_mut() {
            painted(&mut pixel.0, paint);
            pixel.0.swap(0, 2);
        }
        let icon = render_image(key.2, key.2, icon.into_raw());
        self.icons.lock().expect("nothing panics while holding it").insert(key, icon.clone());
        icon
    }

    fn shrink(&self, source: Source, pixels: u32) -> RgbaImage {
        let images = &self.assets.images;
        let path = match source {
            Source::Ui(name) => images.ui_texture(name),
            Source::Type(id) | Source::MarkedType(id) => images.type_icon(id),
            Source::MarketGroup(id) => images.market_group_icon(id).or_else(|| images.ui_texture(FOLDER)),
            Source::MetaGroup(id) => images.meta_group_icon(id),
            Source::Faction(id) => images.faction_icon(id),
            Source::Attribute(id) => images.attribute_icon(id),
        };
        let mut icon = shrunk(&self.decode(path), pixels);
        if let Source::MarkedType(id) = source
            && let Some(marker) = images.type_marker(id)
        {
            // 16 pixels wide on an icon of 64.
            let marker = shrunk(&self.decode(Some(marker)), (pixels / 4).max(1));
            image::imageops::overlay(&mut icon, &marker, 0, 0);
        }
        icon
    }

    /// Lets go of the icons, for when they are shown at another size.
    pub fn forget_icons(&self, cx: &mut App) {
        let icons = std::mem::take(&mut *self.icons.lock().expect("nothing panics while holding it"));
        for icon in icons.into_values() {
            cx.drop_image(icon, None);
        }
    }
}

fn shrunk(image: &RgbaImage, pixels: u32) -> RgbaImage {
    // The colour of a transparent pixel means nothing, so it must not count.
    let mut image = image.clone();
    for pixel in image.pixels_mut() {
        let alpha = u32::from(pixel.0[3]);
        for colour in &mut pixel.0[..3] {
            *colour = (u32::from(*colour) * alpha / 255) as u8;
        }
    }
    let mut image = resize(&image, pixels, pixels, FilterType::Triangle);
    for pixel in image.pixels_mut() {
        let alpha = u32::from(pixel.0[3]).max(1);
        for colour in &mut pixel.0[..3] {
            *colour = (u32::from(*colour) * 255 / alpha).min(255) as u8;
        }
    }
    image
}

fn painted(pixel: &mut [u8; 4], paint: Paint) {
    let [_, red, green, blue] = match paint {
        Paint::Tint(colour) | Paint::Multiply(colour) => colour.to_be_bytes(),
        Paint::Plain | Paint::Grey => [0; 4],
    };
    match paint {
        Paint::Plain => {}
        Paint::Tint(_) => pixel[..3].copy_from_slice(&[red, green, blue]),
        Paint::Multiply(_) => {
            for (own, by) in pixel.iter_mut().zip([red, green, blue]) {
                *own = (u16::from(*own) * u16::from(by) / 255) as u8;
            }
        }
        Paint::Grey => {
            let light = 0.2126 * f32::from(pixel[0]) + 0.7152 * f32::from(pixel[1]) + 0.0722 * f32::from(pixel[2]);
            pixel[..3].fill((light * 1.3).min(255.0) as u8);
        }
    }
}

/// An image for GPUI, which has its pixels as BGRA.
pub fn render_image(width: u32, height: u32, bgra: Vec<u8>) -> Arc<RenderImage> {
    let image = RgbaImage::from_raw(width, height, bgra).expect("four bytes for each pixel");
    Arc::new(RenderImage::new(vec![image::Frame::new(image)]))
}
