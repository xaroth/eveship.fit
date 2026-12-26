use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use assets::Assets;
use gpui::{App, Global, RenderImage};
use image::RgbaImage;
use image::imageops::{FilterType, resize, sample_bilinear};

use crate::theme;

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
    /// EVE's ring of capacitor cells, with how many are lit, and how full that is in percent.
    CapacitorRing {
        columns: u8,
        lit: u8,
        percent: u8,
    },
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
            Source::CapacitorRing { columns, lit, percent } => {
                let cell = self.ui("classes/shipui/capacitorcell");
                return capacitor_ring(&cell, columns, lit, percent, pixels);
            }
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

/// How wide EVE's ring of capacitor cells is, in its pixels.
pub const CAPACITOR_RING: f32 = 30.0;

/// The website masks each cell with a texture and turns its column; GPUI can do neither.
fn capacitor_ring(cell: &RgbaImage, columns: u8, lit: u8, percent: u8, pixels: u32) -> RgbaImage {
    /// How wide the cells of a column are, from the outside in, and how high.
    const WIDTHS: [f32; 3] = [8.0, 6.0, 4.0];
    const HEIGHT: f32 = 4.0;
    /// Samples along each side of a pixel, as the texture is larger than a cell.
    const SAMPLES: u32 = 4;
    let (lit_colour, empty) = (theme::capacitor_lit(f32::from(percent) / 100.0), theme::capacitor_empty());
    let unit = pixels as f32 / CAPACITOR_RING;
    let columns: Vec<_> =
        (0..columns).map(|column| (f32::from(column) / f32::from(columns) * std::f32::consts::TAU).sin_cos()).collect();
    RgbaImage::from_fn(pixels, pixels, |x, y| {
        // The colour multiplied by alpha, and alpha.
        let mut sum = [0.0; 4];
        for sample_at in 0..SAMPLES * SAMPLES {
            let offset = |step: u32| (step as f32 + 0.5) / SAMPLES as f32;
            let x = (x as f32 + offset(sample_at % SAMPLES)) / unit - CAPACITOR_RING / 2.0;
            let y = (y as f32 + offset(sample_at / SAMPLES)) / unit - CAPACITOR_RING / 2.0;
            for (column, &(sin, cos)) in columns.iter().enumerate() {
                let (across, down) = (x * cos + y * sin, y * cos - x * sin + CAPACITOR_RING / 2.0);
                let index = (down / HEIGHT).floor();
                let Some(&width) = WIDTHS.get(index as usize).filter(|_| index >= 0.0) else { continue };
                let (u, v) = (across / width + 0.5, down / HEIGHT - index);
                if !(0.0..1.0).contains(&u) {
                    continue;
                }
                // They light up from the inside out, starting left of the top and going counter-clockwise.
                let order = (columns.len() - 1 - column) * WIDTHS.len() + (WIDTHS.len() - 1 - index as usize);
                let colour = if order < usize::from(lit) { lit_colour } else { empty };
                let mask = sample_bilinear(cell, u, v).map_or(0, |pixel| pixel.0[3]);
                let alpha = colour.a * f32::from(mask) / 255.0;
                for (sum, value) in sum.iter_mut().zip([colour.r, colour.g, colour.b, 1.0]) {
                    *sum += value * alpha;
                }
                break;
            }
        }
        let [red, green, blue, alpha] = sum;
        let straight = |value: f32| if alpha > 0.0 { (value / alpha * 255.0).round() as u8 } else { 0 };
        let alpha_of_pixel = (alpha / (SAMPLES * SAMPLES) as f32 * 255.0).round() as u8;
        image::Rgba([straight(red), straight(green), straight(blue), alpha_of_pixel])
    })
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
