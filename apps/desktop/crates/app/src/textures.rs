use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use assets::Assets;
use gpui::RenderImage;
use image::RgbaImage;

/// Decoded images, to draw with on any thread.
pub struct Textures {
    assets: Arc<Assets>,
    decoded: Mutex<HashMap<PathBuf, Arc<RgbaImage>>>,
}

impl Textures {
    pub fn new(assets: Arc<Assets>) -> Self {
        Self { assets, decoded: Mutex::default() }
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
}

/// An image for GPUI, which has its pixels as BGRA.
pub fn render_image(width: u32, height: u32, bgra: Vec<u8>) -> Arc<RenderImage> {
    let image = RgbaImage::from_raw(width, height, bgra).expect("four bytes for each pixel");
    Arc::new(RenderImage::new(vec![image::Frame::new(image)]))
}
