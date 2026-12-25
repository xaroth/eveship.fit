use gpui::{App, IntoElement, RenderOnce, Window, div, img, prelude::*};

use super::u;
use crate::textures::{Current, Paint, Source};

/// A square image, which keeps its place when there is none.
#[derive(IntoElement)]
pub struct Icon {
    source: Source,
    size: f32,
    paint: Paint,
}

pub fn icon(source: Source, size: f32, paint: Paint) -> Icon {
    Icon { source, size, paint }
}

/// By its path below `res:/ui/texture/`.
pub fn texture(name: &'static str, size: f32) -> Icon {
    icon(Source::Ui(name), size, Paint::Plain)
}

pub fn type_icon(type_id: i32, size: f32) -> Icon {
    icon(Source::MarkedType(type_id), size, Paint::Plain)
}

impl RenderOnce for Icon {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let pixels = self.size * f32::from(window.rem_size()) * window.scale_factor();
        let image = cx
            .try_global::<Current>()
            .and_then(|current| current.0.as_ref())
            .map(|textures| textures.icon(self.source, self.paint, pixels.round() as u32));
        div().flex_none().size(u(self.size)).children(image.map(|image| img(image).size_full()))
    }
}
