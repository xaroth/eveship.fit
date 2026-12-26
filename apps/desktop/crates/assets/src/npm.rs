use std::collections::HashMap;
use std::fs::{self, File};
use std::io::Read;
use std::path::{Component, Path, PathBuf};
use std::time::Duration;

use anyhow::{Context, Result, bail, ensure};
use base64::Engine;
use flate2::read::GzDecoder;
use serde::Deserialize;
use sha2::{Digest, Sha512};

use crate::Progress;

/// Locked by every process that reads the version it is in.
const IN_USE: &str = "in-use";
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

/// The files of a version, which stay until nothing uses them.
pub struct Files {
    pub dir: PathBuf,
    _in_use: File,
}

/// A newer version than the one cached, of which the download has started.
pub struct Download {
    marker: &'static str,
    root: PathBuf,
    version: String,
    integrity: String,
    size: u64,
    body: ureq::Body,
}

impl Package {
    /// The version downloaded last, if it is there.
    pub fn cached(&self, cache: &Path) -> Option<Files> {
        let root = cache.join(self.name);
        Files::open(root.join(self.cached_version(&root)?)).ok()
    }

    /// Asks npm for the newest version; nothing when that is the one cached.
    pub fn check(&self, cache: &Path) -> Result<Option<Download>> {
        self.start_download(cache, None).with_context(|| format!("could not download @eveshipfit/{}", self.name))
    }

    /// As `check`, for one version; offline when that is the one cached.
    pub fn check_version(&self, cache: &Path, version: &str) -> Result<Option<Download>> {
        if self.cached_version(&cache.join(self.name)).as_deref() == Some(version) {
            return Ok(None);
        }
        let download = self.start_download(cache, Some(version));
        download.with_context(|| format!("could not download @eveshipfit/{} {version}", self.name))
    }

    fn start_download(&self, cache: &Path, pinned: Option<&str>) -> Result<Option<Download>> {
        let root = cache.join(self.name);
        let url = format!("https://registry.npmjs.org/@eveshipfit/{}", self.name);
        let mut packument: Packument = serde_json::from_reader(
            agent(CHECK_TIMEOUT)
                .get(&url)
                .header("Accept", "application/vnd.npm.install-v1+json")
                .call()?
                .into_body()
                .into_reader(),
        )?;
        let (version, dist) = match pinned {
            Some(version) => {
                let found = packument.versions.remove(version).context("the version is not published")?;
                (version.to_owned(), found.dist)
            }
            None => {
                newest(packument, self.major).with_context(|| format!("no version {}.x is published", self.major))?
            }
        };
        if self.cached_version(&root).as_ref() == Some(&version) {
            return Ok(None);
        }
        let body = agent(DOWNLOAD_TIMEOUT).get(&dist.tarball).call()?.into_body();
        let size = body.content_length().unwrap_or(0);
        Ok(Some(Download { marker: self.marker, root, version, integrity: dist.integrity, size, body }))
    }

    fn cached_version(&self, root: &Path) -> Option<String> {
        let version = fs::read_to_string(root.join("current")).ok()?.trim().to_owned();
        let usable = parse_version(&version)?.0 == self.major && root.join(&version).join(self.marker).is_file();
        usable.then_some(version)
    }
}

impl Files {
    fn open(dir: PathBuf) -> Result<Self> {
        let in_use = File::create(dir.join(IN_USE))?;
        in_use.lock_shared()?;
        Ok(Self { dir, _in_use: in_use })
    }
}

impl Download {
    /// In bytes; 0 when npm does not tell.
    pub fn size(&self) -> u64 {
        self.size
    }

    pub fn finish(self, progress: &Progress) -> Result<()> {
        let mut tarball = Vec::with_capacity(self.size as usize);
        let mut body = self.body.into_reader();
        let mut chunk = vec![0; 64 * 1024];
        loop {
            let read = body.read(&mut chunk).context("the download stopped")?;
            if read == 0 {
                break;
            }
            tarball.extend_from_slice(&chunk[..read]);
            progress.add(read as u64);
        }
        check_integrity(&tarball, &self.integrity)?;

        // Held until the end, so nothing else changes the folder at the same time.
        fs::create_dir_all(&self.root).with_context(|| self.root.display().to_string())?;
        let lock = File::create(self.root.join("lock"))?;
        lock.lock()?;
        let target = self.root.join(&self.version);
        // Another window can have been faster.
        if !target.join(self.marker).is_file() {
            // Moved into place when complete, so a download that is cut off is never used.
            let staging = self.root.join("partial");
            let _ = fs::remove_dir_all(&staging);
            extract_dist(&tarball, &staging)?;
            ensure!(staging.join(self.marker).is_file(), "the package lacks {}", self.marker);
            let _ = fs::remove_dir_all(&target);
            fs::rename(&staging, &target)?;
        }
        fs::write(self.root.join("current"), &self.version)?;
        prune(&self.root, &self.version);
        Ok(())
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

/// Removes the versions other than `keep` that nothing uses.
fn prune(root: &Path, keep: &str) {
    for entry in fs::read_dir(root).into_iter().flatten().flatten() {
        let dir = entry.path();
        if !dir.is_dir() || entry.file_name() == keep {
            continue;
        }
        let unused = File::create(dir.join(IN_USE)).is_ok_and(|in_use| in_use.try_lock().is_ok());
        if unused {
            let _ = fs::remove_dir_all(dir);
        }
    }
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
    fn keeps_a_version_that_is_in_use() {
        let root = std::env::temp_dir().join(format!("eveship-fit-prune-{}", std::process::id()));
        for version in ["1.0.0", "1.1.0", "1.2.0"] {
            fs::create_dir_all(root.join(version)).unwrap();
        }
        let used = Files::open(root.join("1.1.0")).unwrap();
        prune(&root, "1.2.0");
        assert!(!root.join("1.0.0").exists() && root.join("1.1.0").exists() && root.join("1.2.0").exists());
        drop(used);
        prune(&root, "1.2.0");
        assert!(!root.join("1.1.0").exists());
        fs::remove_dir_all(root).unwrap();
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
