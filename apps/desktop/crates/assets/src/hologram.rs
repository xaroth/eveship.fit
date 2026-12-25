use std::path::{Path, PathBuf};

use anyhow::{Result, anyhow};

use crate::hologram_generated::hologram as fbs;
use crate::images::search;

const NONE: u16 = u16::MAX;

/// Which 3D files belong to which hull.
pub struct Hologram {
    bytes: Vec<u8>,
    dir: PathBuf,
}

#[derive(Clone, Debug)]
pub struct ShipFiles {
    pub mesh: PathBuf,
    /// One for each part of the mesh.
    pub normal_maps: Vec<PathBuf>,
    /// The hull in 3D at rest, as a picture.
    pub screenshot: Option<PathBuf>,
    /// The faces of a cube map: +x, -x, +y, -y, +z, -z.
    pub nebula: Vec<PathBuf>,
    pub grid: PathBuf,
}

impl Hologram {
    pub(crate) fn open(dir: &Path) -> Result<Self> {
        let bytes = crate::read(&dir.join("hologram.dat"))?;
        fbs::root_as_hologram(&bytes).map_err(|error| anyhow!("hologram.dat: {error}"))?;
        Ok(Self { bytes, dir: dir.join("hologram") })
    }

    /// Nothing for a type that is not a hull, or has no mesh.
    pub fn ship(&self, type_id: i32) -> Option<ShipFiles> {
        let root = fbs::root_as_hologram(&self.bytes).expect("verified when opened");
        let (ships, hulls, files) = (root.ships()?, root.hulls()?, root.files()?);
        let ship = ships.get(search(ships.len(), |index| ships.get(index).type_id().cmp(&type_id))?);
        let hull = hulls.get(usize::from(ship.hull()));
        let path = |index: u16, extension: &str| {
            self.dir.join(format!("{:016x}.{extension}", files.get(usize::from(index)).hash()))
        };
        Some(ShipFiles {
            mesh: path(hull.mesh(), "hull"),
            normal_maps: hull.normal_maps()?.iter().map(|index| path(index, "webp")).collect(),
            screenshot: (hull.screenshot() != NONE).then(|| path(hull.screenshot(), "webp")),
            nebula: root.nebula()?.iter().map(|index| path(index, "webp")).collect(),
            grid: path(root.grid(), "webp"),
        })
    }
}
