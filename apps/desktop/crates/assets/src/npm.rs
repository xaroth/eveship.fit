use std::collections::HashMap;
use std::fs;
use std::io::Read;
use std::path::{Component, Path, PathBuf};
use std::time::{Duration, SystemTime};

use anyhow::{Context, Result, bail, ensure};
use base64::Engine;
use flate2::read::GzDecoder;
use serde::Deserialize;
use sha2::{Digest, Sha512};

const CHECK_EVERY: Duration = Duration::from_secs(24 * 60 * 60);
const CHECK_TIMEOUT: Duration = Duration::from_secs(10);
const DOWNLOAD_TIMEOUT: Duration = Duration::from_secs(600);

/// A package of the `@eveshipfit` scope, of which only `dist/` is kept.
pub struct Package {
    pub name: &'static str,
    pub major: u64,
    /// A file of `dist/` that tells the package is there.
    pub marker: &'static str,
}

#[derive(Deserialize)]
struct Packument {
    versions: HashMap<String, Version>,
}

#[derive(Deserialize)]
struct Version {
    dist: Dist,
}

#[derive(Deserialize)]
struct Dist {
    tarball: String,
    integrity: String,
}

impl Package {
    /// The folder with the newest version, or the one cached when npm cannot be reached.
    pub fn ensure(&self, cache: &Path) -> Result<PathBuf> {
        let root = cache.join(self.name);
        fs::create_dir_all(&root).with_context(|| root.display().to_string())?;
        // Held until the end, so nothing else changes the folder at the same time.
        let lock = fs::File::create(root.join("lock"))?;
        lock.lock()?;
        let current = root.join("current");
        let cached = fs::read_to_string(&current)
            .ok()
            .map(|version| version.trim().to_owned())
            .filter(|version| parse_version(version).is_some_and(|(major, ..)| major == self.major))
            .filter(|version| self.is_complete(&root.join(version)));

        if let Some(version) = &cached
            && age(&current).is_some_and(|age| age < CHECK_EVERY)
        {
            return Ok(root.join(version));
        }
        let version = match (self.download_newest(&root), cached) {
            (Ok(version), _) => version,
            (Err(_), Some(version)) => return Ok(root.join(version)),
            (Err(error), None) => {
                return Err(error.context(format!("could not download @eveshipfit/{}", self.name)));
            }
        };
        fs::write(&current, &version)?;
        prune(&root, &version);
        Ok(root.join(version))
    }

    fn is_complete(&self, dir: &Path) -> bool {
        dir.join(self.marker).is_file()
    }

    fn download_newest(&self, root: &Path) -> Result<String> {
        let url = format!("https://registry.npmjs.org/@eveshipfit/{}", self.name);
        let packument: Packument = serde_json::from_reader(
            agent(CHECK_TIMEOUT)
                .get(&url)
                .header("Accept", "application/vnd.npm.install-v1+json")
                .call()?
                .into_body()
                .into_reader(),
        )?;
        let (version, dist) =
            newest(packument, self.major).with_context(|| format!("no version {}.x is published", self.major))?;
        let target = root.join(&version);
        if self.is_complete(&target) {
            return Ok(version);
        }

        let mut tarball = Vec::new();
        agent(DOWNLOAD_TIMEOUT).get(&dist.tarball).call()?.into_body().into_reader().read_to_end(&mut tarball)?;
        check_integrity(&tarball, &dist.integrity)?;

        // Moved into place when complete, so a download that is cut off is never used.
        let staging = root.join("partial");
        let _ = fs::remove_dir_all(&staging);
        extract_dist(&tarball, &staging)?;
        ensure!(self.is_complete(&staging), "the package lacks {}", self.marker);
        let _ = fs::remove_dir_all(&target);
        fs::rename(&staging, &target)?;
        Ok(version)
    }
}

fn newest(packument: Packument, major: u64) -> Option<(String, Dist)> {
    packument
        .versions
        .into_iter()
        .filter_map(|(version, Version { dist })| Some((parse_version(&version)?, version, dist)))
        .filter(|(parsed, ..)| parsed.0 == major)
        .max_by_key(|(parsed, ..)| *parsed)
        .map(|(_, version, dist)| (version, dist))
}

/// `major.minor.patch`; nothing for a pre-release.
fn parse_version(version: &str) -> Option<(u64, u64, u64)> {
    let mut parts = version.split('.').map(|part| part.parse().ok());
    let parsed = (parts.next()??, parts.next()??, parts.next()??);
    parts.next().is_none().then_some(parsed)
}

fn check_integrity(bytes: &[u8], integrity: &str) -> Result<()> {
    let Some(expected) = integrity.strip_prefix("sha512-") else { bail!("unsupported integrity {integrity}") };
    let actual = base64::engine::general_purpose::STANDARD.encode(Sha512::digest(bytes));
    ensure!(actual == expected, "the download does not match its integrity");
    Ok(())
}

fn extract_dist(tarball: &[u8], target: &Path) -> Result<()> {
    fs::create_dir_all(target)?;
    for entry in tar::Archive::new(GzDecoder::new(tarball)).entries()? {
        let mut entry = entry?;
        let path = entry.path()?.into_owned();
        let Ok(path) = path.strip_prefix("package/dist") else { continue };
        let plain = path.components().all(|component| matches!(component, Component::Normal(_)));
        if !entry.header().entry_type().is_file() || !plain {
            continue;
        }
        let path = target.join(path);
        fs::create_dir_all(path.parent().expect("a file is in a folder"))?;
        std::io::copy(&mut entry, &mut fs::File::create(path)?)?;
    }
    Ok(())
}

/// Removes the versions other than `keep`.
fn prune(root: &Path, keep: &str) {
    for entry in fs::read_dir(root).into_iter().flatten().flatten() {
        if entry.path().is_dir() && entry.file_name() != keep {
            let _ = fs::remove_dir_all(entry.path());
        }
    }
}

fn age(path: &Path) -> Option<Duration> {
    SystemTime::now().duration_since(fs::metadata(path).ok()?.modified().ok()?).ok()
}

fn agent(timeout: Duration) -> ureq::Agent {
    ureq::Agent::config_builder().timeout_global(Some(timeout)).build().into()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn takes_the_newest_release_of_the_major_version() {
        let packument = serde_json::from_str(
            r#"{"versions": {
                "14.9.0": {"dist": {"tarball": "a", "integrity": ""}},
                "14.10.0": {"dist": {"tarball": "b", "integrity": ""}},
                "14.11.0-singularity.1": {"dist": {"tarball": "c", "integrity": ""}},
                "15.0.0": {"dist": {"tarball": "d", "integrity": ""}}
            }}"#,
        )
        .unwrap();
        assert_eq!(newest(packument, 14).unwrap().1.tarball, "b");
    }

    #[test]
    fn refuses_a_download_that_does_not_match() {
        let integrity =
            "sha512-7iaw3Ur350mqGo7jwQrpkj9hiYB3Lkc/iBml1JQODbJ6wYX4oOHV+E+IvIh/1nsUNzLDBMxfqa2Ob1f1ACio/w==";
        assert!(check_integrity(b"test", integrity).is_ok());
        assert!(check_integrity(b"tset", integrity).is_err());
        assert!(check_integrity(b"test", "sha1-abc").is_err());
    }
}
