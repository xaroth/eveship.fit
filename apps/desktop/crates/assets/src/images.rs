use std::path::{Path, PathBuf};

use anyhow::{Result, anyhow};

use crate::images_generated::images as fbs;

/// Which image belongs to which type.
pub struct Images {
    bytes: Vec<u8>,
    dir: PathBuf,
}

impl Images {
    pub(crate) fn open(dir: &Path) -> Result<Self> {
        let bytes = crate::read(&dir.join("images.dat"))?;
        fbs::root_as_images(&bytes).map_err(|error| anyhow!("images.dat: {error}"))?;
        Ok(Self { bytes, dir: dir.join("images") })
    }

    /// Without the background of a blueprint, and the marker of its tech level or faction.
    pub fn type_icon(&self, type_id: i32) -> Option<PathBuf> {
        let types = self.root().types()?;
        let index = search(types.len(), |index| types.get(index).type_id().cmp(&type_id))?;
        self.path(types.get(index).icon())
    }

    /// The marker of its tech level or faction, for the top left of its icon.
    pub fn type_marker(&self, type_id: i32) -> Option<PathBuf> {
        let types = self.root().types()?;
        let index = search(types.len(), |index| types.get(index).type_id().cmp(&type_id))?;
        let marker = usize::from(types.get(index).marker());
        let markers = self.root().meta_groups()?;
        (marker < markers.len()).then(|| self.path(markers.get(marker).image()))?
    }

    /// By its path below `res:/ui/texture/`, without extension.
    pub fn ui_texture(&self, name: &str) -> Option<PathBuf> {
        let textures = self.root().ui_textures()?;
        let texture = textures.lookup_by_key(name, |texture, name| texture.key_compare_with_value(name))?;
        self.path(texture.image())
    }

    /// Nothing for a group without an icon of its own.
    pub fn market_group_icon(&self, group: i32) -> Option<PathBuf> {
        self.keyed(self.root().market_groups()?, group)
    }

    pub fn meta_group_icon(&self, group: i32) -> Option<PathBuf> {
        self.keyed(self.root().meta_groups()?, group)
    }

    pub fn attribute_icon(&self, attribute: i32) -> Option<PathBuf> {
        self.keyed(self.root().attributes()?, attribute)
    }

    pub fn faction_icon(&self, faction: i32) -> Option<PathBuf> {
        self.keyed(self.root().factions()?, faction)
    }

    fn keyed(&self, images: flatbuffers::Vector<'_, fbs::KeyedImage>, id: i32) -> Option<PathBuf> {
        let index = search(images.len(), |index| images.get(index).id().cmp(&id))?;
        self.path(images.get(index).image())
    }

    fn root(&self) -> fbs::Images<'_> {
        fbs::root_as_images(&self.bytes).expect("verified when opened")
    }

    fn path(&self, index: u16) -> Option<PathBuf> {
        let images = self.root().images()?;
        let index = usize::from(index);
        (index < images.len()).then(|| self.dir.join(format!("{:016x}.webp", images.get(index).hash())))
    }
}

pub(crate) fn search(len: usize, compare: impl Fn(usize) -> std::cmp::Ordering) -> Option<usize> {
    let (mut low, mut high) = (0, len);
    while low < high {
        let middle = low + (high - low) / 2;
        match compare(middle) {
            std::cmp::Ordering::Equal => return Some(middle),
            std::cmp::Ordering::Less => low = middle + 1,
            std::cmp::Ordering::Greater => high = middle,
        }
    }
    None
}
