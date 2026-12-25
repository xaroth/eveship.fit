use image::RgbaImage;
use rayon::prelude::*;

use super::UNITS;

/// Red, green, blue and alpha from 0 to 1, with the colours multiplied by alpha.
pub type Colour = [f32; 4];

pub const CLEAR: Colour = [0.0; 4];

/// A part of the wheel to draw on, in EVE's pixels from the middle of the wheel.
pub struct Canvas {
    /// The pixels of the screen, from the top left of the wheel.
    left: i32,
    top: i32,
    width: u32,
    height: u32,
    /// Pixels of the screen for each of EVE's.
    scale: f32,
    pixels: Vec<Colour>,
}

impl Canvas {
    /// Covers a square.
    pub fn new(centre: (f32, f32), size: f32, scale: f32) -> Self {
        let low = |at: f32| ((at - size / 2.0 + UNITS / 2.0) * scale).floor() as i32;
        let high = |at: f32| ((at + size / 2.0 + UNITS / 2.0) * scale).ceil() as i32;
        let (left, top) = (low(centre.0), low(centre.1));
        let (width, height) = ((high(centre.0) - left).max(1) as u32, (high(centre.1) - top).max(1) as u32);
        Self { left, top, width, height, scale, pixels: vec![CLEAR; (width * height) as usize] }
    }

    /// Draws a square, turned around its centre. `shade` gives the colour of a place in it, from 0 to 1.
    pub fn square(&mut self, centre: (f32, f32), size: f32, degrees: f32, shade: impl Fn(f32, f32) -> Colour + Sync) {
        let (sin, cos) = degrees.to_radians().sin_cos();
        let side = size * self.scale;
        let x = (centre.0 + UNITS / 2.0) * self.scale - self.left as f32;
        let y = (centre.1 + UNITS / 2.0) * self.scale - self.top as f32;
        let width = self.width as usize;
        self.pixels.par_chunks_mut(width).enumerate().for_each(|(row, pixels)| {
            for (column, pixel) in pixels.iter_mut().enumerate() {
                let (dx, dy) = ((column as f32 + 0.5 - x) / side, (row as f32 + 0.5 - y) / side);
                let (u, v) = (dx * cos + dy * sin + 0.5, dy * cos - dx * sin + 0.5);
                if (0.0..=1.0).contains(&u) && (0.0..=1.0).contains(&v) {
                    let colour = shade(u, v);
                    for (below, above) in pixel.iter_mut().zip(colour) {
                        *below = above + *below * (1.0 - colour[3]);
                    }
                }
            }
        });
    }

    /// The left and top, and the width and height, in pixels of the screen; and the pixels as BGRA, as GPUI wants
    /// them: with the colours not multiplied by alpha.
    pub fn finish(self) -> ([i32; 2], [u32; 2], Vec<u8>) {
        let byte = |value: f32| (value.clamp(0.0, 1.0) * 255.0 + 0.5) as u8;
        let bytes = self
            .pixels
            .iter()
            .flat_map(|&[red, green, blue, alpha]| {
                let divide = |colour: f32| if alpha > 0.0 { byte(colour / alpha) } else { 0 };
                [divide(blue), divide(green), divide(red), byte(alpha)]
            })
            .collect();
        ([self.left, self.top], [self.width, self.height], bytes)
    }
}

/// The colour of a place in an image, from 0 to 1, between those of the four pixels around it.
pub fn sample(image: &RgbaImage, u: f32, v: f32) -> Colour {
    let (right, bottom) = (image.width() as i32 - 1, image.height() as i32 - 1);
    let (x, y) = (u * image.width() as f32 - 0.5, v * image.height() as f32 - 0.5);
    let (left, top) = (x.floor(), y.floor());
    let (dx, dy) = (x - left, y - top);
    let mut colour = CLEAR;
    for (column, row, share) in
        [(0, 0, (1.0 - dx) * (1.0 - dy)), (1, 0, dx * (1.0 - dy)), (0, 1, (1.0 - dx) * dy), (1, 1, dx * dy)]
    {
        let x = (left as i32 + column).clamp(0, right) as u32;
        let y = (top as i32 + row).clamp(0, bottom) as u32;
        let [red, green, blue, alpha] = image.get_pixel(x, y).0.map(|value| f32::from(value) / 255.0);
        let share = share * alpha;
        for (sum, value) in colour.iter_mut().zip([red, green, blue, 1.0]) {
            *sum += value * share;
        }
    }
    colour
}

pub fn fade(colour: Colour, opacity: f32) -> Colour {
    colour.map(|value| value * opacity)
}

pub fn tint(colour: u32, alpha: f32) -> Colour {
    let [_, red, green, blue] = colour.to_be_bytes().map(|value| f32::from(value) / 255.0 * alpha);
    [red, green, blue, alpha]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn covers_the_square_in_pixels_of_the_screen() {
        let mut canvas = Canvas::new((UNITS / 2.0, 0.0), 20.0, 2.0);
        canvas.square((UNITS / 2.0, 0.0), 20.0, 0.0, |_, _| tint(0x336699, 0.5));
        let (place, size, bytes) = canvas.finish();
        assert_eq!((place, size), ([1124, 552], [40, 40]));
        assert_eq!(&bytes[..4], [0x99, 0x66, 0x33, 128]);
        assert_eq!(bytes.len(), 40 * 40 * 4);
    }
}
