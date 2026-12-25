//! The damage profiles people made, kept by name, and the one the ehp is for.

use std::path::{Path, PathBuf};

use anyhow::{Context as _, Result};
use fitting::DamageProfile;
use serde_json::{Value, json};

pub const UNIFORM: DamageProfile = DamageProfile { em: 25.0, explosive: 25.0, kinetic: 25.0, thermal: 25.0 };

/// In the order the website has them: EM, thermal, kinetic and explosive.
pub fn amounts(profile: &DamageProfile) -> [f64; 4] {
    [profile.em, profile.thermal, profile.kinetic, profile.explosive]
}

#[derive(Clone)]
pub struct Named {
    pub name: String,
    pub profile: DamageProfile,
}

/// The file has what the website keeps in the browser; which one is picked is not kept, as there.
pub struct DamageProfiles {
    path: PathBuf,
    list: Vec<Named>,
    current: Option<String>,
}

impl DamageProfiles {
    pub fn open(dir: &Path) -> Self {
        let path = dir.join("damage-profiles.json");
        let list = std::fs::read(&path).ok().and_then(|bytes| {
            serde_json::from_slice::<Vec<Value>>(&bytes)
                .inspect_err(|error| eprintln!("Cannot read {}: {error}", path.display()))
                .ok()
        });
        let list = list.unwrap_or_default().iter().filter_map(parse).collect();
        Self { path, list, current: None }
    }

    pub fn list(&self) -> &[Named] {
        &self.list
    }

    /// Nothing for uniform.
    pub fn current(&self) -> Option<&Named> {
        self.list.iter().find(|one| Some(&one.name) == self.current.as_ref())
    }

    pub fn select(&mut self, name: Option<String>) {
        self.current = name;
    }

    /// Takes the place of `replacing`, or of the profile with the same name; otherwise goes at the end.
    pub fn save(&mut self, profile: Named, replacing: Option<&str>) {
        if replacing.is_some() && replacing == self.current.as_deref() {
            self.current = Some(profile.name.clone());
        }
        let replacing = replacing.unwrap_or(&profile.name).to_owned();
        self.list.retain(|one| one.name != profile.name || one.name == replacing);
        match self.list.iter_mut().find(|one| one.name == replacing) {
            Some(same) => *same = profile,
            None => self.list.push(profile),
        }
        self.write();
    }

    pub fn remove(&mut self, name: &str) {
        self.list.retain(|one| one.name != name);
        if self.current.as_deref() == Some(name) {
            self.current = None;
        }
        self.write();
    }

    fn write(&self) {
        let write = || -> Result<()> {
            let dir = self.path.parent().context("the file is in a directory")?;
            std::fs::create_dir_all(dir)?;
            let list: Vec<Value> =
                self.list.iter().map(|one| json!({ "name": one.name, "profile": one.profile })).collect();
            std::fs::write(&self.path, serde_json::to_vec(&list)?)?;
            Ok(())
        };
        if let Err(error) = write() {
            eprintln!("Cannot write {}: {error:#}", self.path.display());
        }
    }
}

fn parse(value: &Value) -> Option<Named> {
    let amount = |damage| value["profile"][damage].as_f64().filter(|amount| *amount >= 0.0);
    let profile = DamageProfile {
        em: amount("em")?,
        explosive: amount("explosive")?,
        kinetic: amount("kinetic")?,
        thermal: amount("thermal")?,
    };
    let any = amounts(&profile).iter().any(|amount| *amount > 0.0);
    any.then(|| Some(Named { name: value["name"].as_str()?.to_owned(), profile }))?
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_profiles_by_name() {
        let dir = std::env::temp_dir().join(format!("eveship-fit-profiles-{}", std::process::id()));
        let named = |name: &str| Named { name: name.to_owned(), profile: UNIFORM };
        let mut profiles = DamageProfiles::open(&dir);
        profiles.save(named("A"), None);
        profiles.save(named("B"), None);
        profiles.select(Some("A".to_owned()));
        profiles.save(named("C"), Some("A"));
        assert_eq!(profiles.current().map(|one| one.name.as_str()), Some("C"));
        let names = |profiles: &DamageProfiles| profiles.list().iter().map(|one| one.name.clone()).collect::<Vec<_>>();
        assert_eq!(names(&DamageProfiles::open(&dir)), ["C", "B"]);
        profiles.remove("C");
        assert!(profiles.current().is_none());

        let broken = r#"[{"name":"D"},{"name":"E","profile":{"em":0,"thermal":0,"kinetic":0,"explosive":0}}]"#;
        std::fs::write(dir.join("damage-profiles.json"), broken).unwrap();
        assert!(DamageProfiles::open(&dir).list().is_empty());
        std::fs::remove_dir_all(dir).unwrap();
    }
}
