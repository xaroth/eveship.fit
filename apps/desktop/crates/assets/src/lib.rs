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

use std::path::Path;
use std::sync::atomic::{AtomicU64, Ordering};

use anyhow::{Context, Result};

pub use hologram::{Hologram, ShipFiles};
pub use images::Images;
use npm::{Files, Package};

/// Pinned to the major versions the readers here and the engine understand.
const SDE: Package = Package { name: "sde", major: 14, marker: "sde.dat" };
const IMAGES: Package = Package { name: "images", major: 3, marker: "images.dat" };
const HOLOGRAM: Package = Package { name: "hologram", major: 1, marker: "hologram.dat" };

const PACKAGES: [&Package; 3] = [&SDE, &IMAGES, &HOLOGRAM];

pub struct Assets {
    sde: Files,
    pub images: Images,
    pub hologram: Hologram,
    _in_use: [Files; 2],
}

/// How far a download is; any thread can look.
#[derive(Default)]
pub struct Progress {
    done: AtomicU64,
    total: AtomicU64,
}

impl Progress {
    /// Downloaded and to download in all, in bytes; the latter is 0 until it is known.
    pub fn bytes(&self) -> (u64, u64) {
        (self.done.load(Ordering::Relaxed), self.total.load(Ordering::Relaxed))
    }

    fn add(&self, bytes: u64) {
        self.done.fetch_add(bytes, Ordering::Relaxed);
    }
}

impl Assets {
    /// Opens the data cached in `dir`; nothing when some of it is missing.
    pub fn cached(dir: &Path) -> Result<Option<Self>> {
        let [Some(sde), Some(images), Some(hologram)] = PACKAGES.map(|package| package.cached(dir)) else {
            return Ok(None);
        };
        Ok(Some(Self {
            sde,
            images: Images::open(&images.dir)?,
            hologram: Hologram::open(&hologram.dir)?,
            _in_use: [images, hologram],
        }))
    }

    /// Brings the data cached in `dir` up to date, and tells whether it changed. Blocks.
    pub fn update(dir: &Path, progress: &Progress) -> Result<bool> {
        let downloads = in_parallel(PACKAGES, |package| package.check(dir))?;
        let downloads: Vec<_> = downloads.into_iter().flatten().collect();
        let changed = !downloads.is_empty();
        // Known before the first byte counts, so the progress never goes back.
        progress.done.store(0, Ordering::Relaxed);
        progress.total.store(downloads.iter().map(npm::Download::size).sum(), Ordering::Relaxed);
        in_parallel(downloads, |download| download.finish(progress))?;
        Ok(changed)
    }

    /// Opens the data cached in `dir`, downloading it first when it is missing. Blocks.
    pub fn load(dir: &Path) -> Result<Self> {
        if let Some(cached) = Self::cached(dir)? {
            return Ok(cached);
        }
        Self::update(dir, &Progress::default())?;
        Self::cached(dir)?.context("the download is incomplete")
    }

    pub fn sde(&self) -> Result<Vec<u8>> {
        read(&self.sde.dir.join("sde.dat"))
    }

    /// Text only a user interface shows.
    pub fn texts(&self) -> Result<Vec<u8>> {
        read(&self.sde.dir.join("texts.dat"))
    }

    /// The type names in every language EVE supports.
    pub fn names(&self) -> Result<Vec<u8>> {
        read(&self.sde.dir.join("names.dat"))
    }
}

/// `sde.dat` and `names.dat` of exactly `version`, downloaded when missing. Blocks. Only this version is kept in `dir`,
/// so it cannot be the folder of `Assets`.
pub fn pinned_sde(dir: &Path, version: &str) -> Result<(Vec<u8>, Vec<u8>)> {
    if let Some(download) = SDE.check_version(dir, version)? {
        download.finish(&Progress::default())?;
    }
    let files = SDE.cached(dir).context("the download is incomplete")?;
    Ok((read(&files.dir.join("sde.dat"))?, read(&files.dir.join("names.dat"))?))
}

fn in_parallel<T: Send, R: Send>(
    items: impl IntoIterator<Item = T>,
    run: impl Fn(T) -> Result<R> + Sync,
) -> Result<Vec<R>> {
    let run = &run;
    std::thread::scope(|scope| {
        let threads: Vec<_> = items.into_iter().map(|item| scope.spawn(move || run(item))).collect();
        threads.into_iter().map(|thread| thread.join().expect("a download does not panic")).collect()
    })
}

fn read(path: &Path) -> Result<Vec<u8>> {
    std::fs::read(path).with_context(|| path.display().to_string())
}
