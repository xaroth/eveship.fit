use std::path::{Path, PathBuf};

use anyhow::{Context as _, Result};
use fitting::{Fit, is_same};

/// The fits saved on this computer.
pub struct Saved {
    path: PathBuf,
    fits: Vec<Fit>,
}

impl Saved {
    pub fn open(dir: &Path) -> Self {
        let path = dir.join("fits.json");
        let fits = match std::fs::read(&path) {
            Ok(bytes) => serde_json::from_slice(&bytes).unwrap_or_else(|error| {
                // The next save would write over it.
                eprintln!("Cannot read {}: {error}", path.display());
                let _ = std::fs::rename(&path, dir.join("fits.damaged.json"));
                Vec::new()
            }),
            Err(_) => Vec::new(),
        };
        Self { path, fits }
    }

    pub fn fits(&self) -> &[Fit] {
        &self.fits
    }

    /// A hull has one fit of a name.
    pub fn same_name(&self, fit: &Fit) -> Option<&Fit> {
        self.fits.iter().find(|one| is_for(one, fit))
    }

    /// Whether a fit is saved as it is.
    pub fn has(&self, fit: &Fit) -> bool {
        self.same_name(fit).is_some_and(|saved| is_same(saved, fit))
    }

    pub fn save(&mut self, fit: Fit) -> Result<()> {
        let mut fits = self.fits.clone();
        match fits.iter_mut().find(|one| is_for(one, &fit)) {
            Some(same) => *same = fit,
            None => fits.push(fit),
        }
        self.write(fits)
    }

    pub fn remove(&mut self, fit: &Fit) -> Result<()> {
        self.write(self.fits.iter().filter(|one| !is_for(one, fit)).cloned().collect())
    }

    fn write(&mut self, fits: Vec<Fit>) -> Result<()> {
        let dir = self.path.parent().context("the file is in a directory")?;
        std::fs::create_dir_all(dir).with_context(|| dir.display().to_string())?;
        // Moved in place, so it is never half written.
        let partial = self.path.with_extension("partial");
        std::fs::write(&partial, serde_json::to_vec(&fits)?).with_context(|| partial.display().to_string())?;
        std::fs::rename(&partial, &self.path).with_context(|| self.path.display().to_string())?;
        self.fits = fits;
        Ok(())
    }
}

fn is_for(a: &Fit, b: &Fit) -> bool {
    a.ship.type_id == b.ship.type_id && a.name == b.name
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_one_fit_of_a_name_for_each_hull() {
        let dir = std::env::temp_dir().join(format!("eveship-fit-saved-{}", std::process::id()));
        let fit = |ship, name: &str| Fit { name: Some(name.to_owned()), ..fitting::empty_fit(ship) };
        let mut saved = Saved::open(&dir);
        for one in [fit(587, "A"), fit(587, "B"), fit(588, "A"), fit(587, "A")] {
            saved.save(one).unwrap();
        }
        assert_eq!(Saved::open(&dir).fits().len(), 3);
        saved.remove(&fit(587, "A")).unwrap();
        assert_eq!(Saved::open(&dir).fits().len(), 2);

        std::fs::write(dir.join("fits.json"), "[{").unwrap();
        assert!(Saved::open(&dir).fits().is_empty());
        assert!(dir.join("fits.damaged.json").exists());
        std::fs::remove_dir_all(dir).unwrap();
    }
}
