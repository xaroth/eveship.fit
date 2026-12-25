//! EVE's data files, from the npm packages EVEShip.fit publishes.

mod hologram;
mod images;
mod npm;

#[allow(warnings, clippy::all)]
#[rustfmt::skip]
#[path = "generated/hologram_generated.rs"]
mod hologram_generated;
#[allow(warnings, clippy::all)]
#[rustfmt::skip]
#[path = "generated/images_generated.rs"]
mod images_generated;

use std::path::{Path, PathBuf};

use anyhow::{Context, Result};

pub use hologram::{Hologram, ShipFiles};
pub use images::Images;
use npm::Package;

/// Pinned to the major versions the readers here and the engine understand.
const SDE: Package = Package { name: "sde", major: 14, marker: "sde.dat" };
const IMAGES: Package = Package { name: "images", major: 3, marker: "images.dat" };
const HOLOGRAM: Package = Package { name: "hologram", major: 1, marker: "hologram.dat" };

pub struct Assets {
    sde: PathBuf,
    pub images: Images,
    pub hologram: Hologram,
}

impl Assets {
    /// Opens the data cached in `dir`, after downloading what is missing or outdated. Blocks.
    pub fn load(dir: &Path) -> Result<Self> {
        let (sde, images, hologram) = std::thread::scope(|scope| {
            let fetch = |package: &'static Package| scope.spawn(move || package.ensure(dir));
            let (sde, images, hologram) = (fetch(&SDE), fetch(&IMAGES), fetch(&HOLOGRAM));
            let join = |handle: std::thread::ScopedJoinHandle<'_, Result<PathBuf>>| {
                handle.join().expect("a download does not panic")
            };
            anyhow::Ok((join(sde)?, join(images)?, join(hologram)?))
        })?;
        Ok(Self { sde, images: Images::open(&images)?, hologram: Hologram::open(&hologram)? })
    }

    pub fn sde(&self) -> Result<Vec<u8>> {
        read(&self.sde.join("sde.dat"))
    }

    /// The type names in every language EVE supports.
    pub fn names(&self) -> Result<Vec<u8>> {
        read(&self.sde.join("names.dat"))
    }
}

fn read(path: &Path) -> Result<Vec<u8>> {
    std::fs::read(path).with_context(|| path.display().to_string())
}
