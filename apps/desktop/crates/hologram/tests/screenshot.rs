//! Compares with the screenshots the package takes of its WebGL viewer. Needs a GPU, or lavapipe; downloads the
//! hologram files the first time.

use std::path::Path;

use hologram::{Camera, Mesh, Model, Renderer};

fn open(path: &Path) -> image::RgbaImage {
    image::open(path).unwrap().to_rgba8()
}

#[test]
fn looks_like_the_website() {
    let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/eve-data");
    let hologram = assets::Assets::load(&data).unwrap().hologram;
    let mut renderer = Renderer::new().unwrap();
    // A frigate, a battleship with several parts, a titan and a citadel.
    for ship in [587, 17738, 671, 35832] {
        let files = hologram.ship(ship).unwrap();
        renderer
            .load(&Model {
                mesh: Mesh::read(&std::fs::read(&files.mesh).unwrap()).unwrap(),
                normal_maps: files.normal_maps.iter().map(|path| open(path)).collect(),
                nebula: files.nebula.iter().map(|path| open(path)).collect(),
                grid: open(&files.grid),
            })
            .unwrap();
        let expected = open(&files.screenshot.unwrap());
        let frame = renderer.draw(&Camera::default().eye(), expected.width()).unwrap();

        let off: u64 = expected
            .pixels()
            .zip(frame.bgra.as_chunks::<4>().0)
            .map(|(rgba, bgra)| (0..3).map(|i| u64::from(rgba[i].abs_diff(bgra[2 - i]))).sum::<u64>())
            .sum();
        let mean = off as f64 / f64::from(expected.width() * expected.height() * 3);
        println!("{ship}: off by {mean:.2} of 255 on average");
        if let Ok(dir) = std::env::var("SCREENSHOTS") {
            // The website, this, and ten times the difference.
            let (width, height) = expected.dimensions();
            let picture = image::RgbImage::from_fn(width * 3, height, |x, y| {
                let at = ((y * width + x % width) * 4) as usize;
                let here: [u8; 3] = std::array::from_fn(|i| frame.bgra[at + 2 - i]);
                let there: [u8; 3] = std::array::from_fn(|i| expected.get_pixel(x % width, y)[i]);
                image::Rgb(match x / width {
                    0 => there,
                    1 => here,
                    _ => std::array::from_fn(|i| here[i].abs_diff(there[i]).saturating_mul(10)),
                })
            });
            picture.save(Path::new(&dir).join(format!("hologram-{ship}.png"))).unwrap();
        }
        assert!(mean < 5.0, "{ship} is off by {mean:.2}");
    }
}
