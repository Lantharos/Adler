//! Files from the releases of others, fetched once and kept.

use std::{
    fs,
    io::Read,
    os::unix::fs::PermissionsExt,
    path::{Path, PathBuf},
};

use sha2::{Digest, Sha256};

use crate::ui::Step;

/// A file of a release, the same every time it's fetched.
pub struct Pinned {
    pub name: &'static str,
    pub url: &'static str,
    pub sha256: &'static str,
}

impl Pinned {
    /// Where the file is, after fetching it into `cache` if it isn't there.
    pub fn get(&self, cache: &Path, step: &Step) -> Result<PathBuf, String> {
        let path = cache.join(self.name);
        if path.is_file() {
            return Ok(path);
        }
        step.note(&format!("Fetching {}", self.name));
        let failed =
            |error: &dyn std::fmt::Display| format!("couldn't fetch {}: {error}", self.url);
        let mut bytes = Vec::new();
        ureq::get(self.url)
            .call()
            .map_err(|error| failed(&error))?
            .into_body()
            .into_reader()
            .read_to_end(&mut bytes)
            .map_err(|error| failed(&error))?;
        let digest: String = Sha256::digest(&bytes)
            .iter()
            .map(|byte| format!("{byte:02x}"))
            .collect();
        if digest != self.sha256 {
            return Err(failed(&"it isn't the file it should be"));
        }
        let place = || {
            fs::create_dir_all(cache)?;
            let partial = path.with_extension(format!("{}.part", std::process::id()));
            fs::write(&partial, &bytes)?;
            fs::set_permissions(&partial, fs::Permissions::from_mode(0o755))?;
            fs::rename(&partial, &path)
        };
        place().map_err(|error| format!("couldn't write {}: {error}", path.display()))?;
        Ok(path)
    }
}
