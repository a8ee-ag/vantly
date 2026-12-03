//! Vantly's own copy of Ansible, with its own Python, in Vantly's data
//! folder: nothing of the system is changed and no administrator is asked.
//! Every file is checked against a SHA-256 built into Vantly before it is
//! unpacked. Everything public is listed here; the files are private.

mod catalog;
mod fetch;
mod install;
mod pieces;

pub use catalog::{EXTENSIONS, Extension, Piece, base_size, extension_pieces};
pub use install::{Install, Progress, Updates};

use crate::storage::{JsonFile, data_dir};
use serde::{Deserialize, Serialize};
use std::{
    fs, io,
    path::{Path, PathBuf},
};

const PYTHON: &str = "python/bin/python3.14";
const SITE: &str = "python/lib/python3.14/site-packages";
pub(super) const COLLECTIONS: &str = "collections";

/// What is installed, from the copy's own record.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Installed {
    base: String,
    pub extensions: Vec<String>,
}

impl Installed {
    /// Installed by a version of Vantly with other files.
    pub fn outdated(&self) -> bool {
        self.base != pieces::BASE_VERSION
    }
}

/// The folder the copy lives in, whether or not it is there.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OwnAnsible(PathBuf);

impl OwnAnsible {
    /// The files are for Macs with Apple chips: there is no current
    /// `cryptography` package for Intel ones.
    pub fn supported() -> bool {
        cfg!(all(target_os = "macos", target_arch = "aarch64"))
    }

    pub fn default_location() -> Option<Self> {
        data_dir().map(|dir| Self(dir.join("ansible")))
    }

    pub fn at(root: PathBuf) -> Self {
        Self(root)
    }

    pub fn root(&self) -> &Path {
        &self.0
    }

    pub(super) fn python(&self) -> PathBuf {
        self.0.join(PYTHON)
    }

    /// Written last, so a half-made copy does not count.
    fn record(&self) -> JsonFile {
        JsonFile::at(self.0.join("installed.json"), 1)
    }

    pub fn installed(&self) -> Option<Installed> {
        let record: Option<Installed> = self.record().load_value().ok()?;
        record.filter(|_| self.python().is_file())
    }

    /// Takes the copy out of use at once, then deletes it.
    pub fn remove(&self) -> io::Result<()> {
        if !self.0.exists() {
            return Ok(());
        }
        let aside = install::sibling(&self.0)?;
        fs::rename(&self.0, &aside)?;
        fs::remove_dir_all(&aside)
    }
}

// They pack and unpack with the system tools of macOS.
#[cfg(all(test, unix))]
#[path = "../tests/own.rs"]
mod tests;
