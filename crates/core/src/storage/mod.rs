//! Versioned JSON files in the app data folder, replaced atomically on save.
//! Files about servers (`servers.json`, `keys.json`, `forwards.json`,
//! `playbooks.json`) are
//! sealed with the session key; only `settings.json` stays plain. Files and
//! the folder are readable by the user only (0600 / 0700).

mod migrate;

pub use migrate::{MigrateError, forget_sealed, migrate};

use serde::{Serialize, de::DeserializeOwned};
use std::{
    fs,
    io::{self, Write},
    os::unix::fs::{OpenOptionsExt, PermissionsExt},
    path::{Path, PathBuf},
};
use thiserror::Error;
use vantly_i18n::{Message, Text};
use vantly_secrets::{SessionKey, is_sealed_file, open_file, seal_file};

#[derive(Debug, Error)]
pub enum StoreError {
    #[error("could not read or save the file: {0}")]
    Io(#[from] io::Error),
    #[error("the file is damaged: {0}")]
    Corrupt(#[from] serde_json::Error),
    #[error("the file comes from a newer version of the app")]
    NewerFormat,
    /// A plain file where a sealed one belongs: replaced from outside.
    #[error("the file is not encrypted")]
    NotSealed,
    /// Does not open with the session key: damaged or replaced.
    #[error("the encrypted file does not open")]
    Unreadable,
    #[error(transparent)]
    Secret(vantly_secrets::SecretError),
    /// The file opened but an entry breaks the rules (a duplicate id, say).
    #[error("an entry in the file is invalid: {0:?}")]
    Invalid(Message),
}

impl From<&StoreError> for Message {
    fn from(error: &StoreError) -> Self {
        match error {
            StoreError::Io(error) => Message::from(Text::StoreIo).with("reason", error.to_string()),
            StoreError::Corrupt(error) => {
                Message::from(Text::StoreCorrupt).with("reason", error.to_string())
            }
            StoreError::NewerFormat => Text::StoreNewer.into(),
            StoreError::NotSealed => Text::StoreNotSealed.into(),
            StoreError::Unreadable => Text::StoreUnreadable.into(),
            StoreError::Secret(error) => error.into(),
            StoreError::Invalid(message) => message.clone(),
        }
    }
}
vantly_i18n::owned_message!(StoreError);

impl From<&MigrateError> for Message {
    fn from(error: &MigrateError) -> Self {
        let reason = Message::from(&error.error);
        match error.file {
            Some(file) => Message::from(Text::SealFailed)
                .with("file", file)
                .with("reason", reason),
            None => Message::from(Text::SealFailedGeneral).with("reason", reason),
        }
    }
}

#[derive(serde::Deserialize)]
struct Header {
    version: u32,
}

#[derive(serde::Deserialize)]
struct Envelope<T> {
    // The first server list was saved under "servers".
    #[serde(alias = "servers")]
    items: Vec<T>,
}

#[derive(serde::Serialize)]
struct EnvelopeRef<'a, T> {
    version: u32,
    items: &'a [T],
}

#[derive(serde::Deserialize)]
struct ValueEnvelope<T> {
    value: T,
}

#[derive(serde::Serialize)]
struct ValueEnvelopeRef<'a, T> {
    version: u32,
    value: &'a T,
}

/// `~/Library/Application Support/vantly` on macOS.
pub fn data_dir() -> Option<PathBuf> {
    dirs::data_dir().map(|dir| dir.join("vantly"))
}

#[derive(Clone)]
pub struct JsonFile {
    path: PathBuf,
    version: u32,
    /// Sealed files open only with this key; the file name is bound in.
    seal: Option<SessionKey>,
}

impl PartialEq for JsonFile {
    fn eq(&self, other: &Self) -> bool {
        self.path == other.path
            && self.version == other.version
            && self.seal.is_some() == other.seal.is_some()
    }
}

impl JsonFile {
    /// A plain file in the data folder (settings only).
    pub fn in_data_dir(name: &str, version: u32) -> Option<Self> {
        data_dir().map(|dir| Self::at(dir.join(name), version))
    }

    /// A file in the data folder sealed with the session key.
    pub fn sealed_in_data_dir(name: &str, version: u32, session: &SessionKey) -> Option<Self> {
        Self::in_data_dir(name, version).map(|file| file.sealed(session))
    }

    pub fn at(path: PathBuf, version: u32) -> Self {
        Self {
            path,
            version,
            seal: None,
        }
    }

    pub fn sealed(mut self, session: &SessionKey) -> Self {
        self.seal = Some(session.clone());
        self
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    fn name(&self) -> String {
        file_name(&self.path)
    }

    /// The file's JSON; `None` when it does not exist.
    fn read(&self) -> Result<Option<Vec<u8>>, StoreError> {
        let raw = match fs::read(&self.path) {
            Ok(raw) => raw,
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
            Err(error) => return Err(error.into()),
        };
        let Some(session) = &self.seal else {
            return Ok(Some(raw));
        };
        if !is_sealed_file(&raw) {
            return Err(StoreError::NotSealed);
        }
        let json = open_file(session, &self.name(), &raw).map_err(|_| StoreError::Unreadable)?;
        Ok(Some(json.to_vec()))
    }

    /// A missing file is an empty list; a damaged one is an error, never silently replaced.
    pub fn load<T: DeserializeOwned>(&self) -> Result<Vec<T>, StoreError> {
        let Some(raw) = self.read()? else {
            return Ok(Vec::new());
        };
        if serde_json::from_slice::<Header>(&raw)?.version > self.version {
            return Err(StoreError::NewerFormat);
        }
        Ok(serde_json::from_slice::<Envelope<T>>(&raw)?.items)
    }

    pub fn save<T: Serialize>(&self, items: &[T]) -> Result<(), StoreError> {
        let body = serde_json::to_vec_pretty(&EnvelopeRef {
            version: self.version,
            items,
        })?;
        self.write(&body)
    }

    /// A single value instead of a list (settings); missing file = default.
    pub fn load_value<T: DeserializeOwned + Default>(&self) -> Result<T, StoreError> {
        let Some(raw) = self.read()? else {
            return Ok(T::default());
        };
        if serde_json::from_slice::<Header>(&raw)?.version > self.version {
            return Err(StoreError::NewerFormat);
        }
        Ok(serde_json::from_slice::<ValueEnvelope<T>>(&raw)?.value)
    }

    pub fn save_value<T: Serialize>(&self, value: &T) -> Result<(), StoreError> {
        let body = serde_json::to_vec_pretty(&ValueEnvelopeRef {
            version: self.version,
            value,
        })?;
        self.write(&body)
    }

    fn write(&self, body: &[u8]) -> Result<(), StoreError> {
        let body = match &self.seal {
            Some(session) => seal_file(session, &self.name(), body),
            None => body.to_vec(),
        };
        write_private(&self.path, &body)
    }
}

fn file_name(path: &Path) -> String {
    path.file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_default()
}

/// Replaces `path` atomically with a file only the user can read, in a
/// folder only the user can open. A failed write leaves no temp file
/// behind, and the rename is flushed to disk with the folder.
fn write_private(path: &Path, body: &[u8]) -> Result<(), StoreError> {
    let dir = path.parent().unwrap_or_else(|| Path::new("."));
    fs::create_dir_all(dir)?;
    fs::set_permissions(dir, fs::Permissions::from_mode(0o700))?;
    let (tmp, file) = create_temp(dir, path)?;
    if let Err(error) = fill_and_rename(file, body, &tmp, path) {
        let _ = fs::remove_file(&tmp);
        return Err(error.into());
    }
    // The rename is an entry in the folder: until the folder is flushed, a
    // crash may bring back the old file, or none.
    fs::File::open(dir)?.sync_all()?;
    Ok(())
}

fn fill_and_rename(mut file: fs::File, body: &[u8], tmp: &Path, path: &Path) -> io::Result<()> {
    file.write_all(body)?;
    file.sync_all()?;
    drop(file);
    fs::rename(tmp, path)
}

/// A new temp file next to `path` under a random name. `create_new` is
/// O_CREAT|O_EXCL: a file or a planted symlink already at that name makes
/// the open fail instead of being followed or reused.
fn create_temp(dir: &Path, path: &Path) -> io::Result<(PathBuf, fs::File)> {
    let mut attempts = 0;
    loop {
        let mut random = [0u8; 8];
        getrandom::fill(&mut random).map_err(|error| io::Error::other(error.to_string()))?;
        let suffix: String = random.iter().map(|b| format!("{b:02x}")).collect();
        let tmp = dir.join(format!(".{}.{suffix}.tmp", file_name(path)));
        let opened = fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(0o600)
            .open(&tmp);
        match opened {
            Ok(file) => {
                // The umask may have taken bits away; set the mode exactly.
                if let Err(error) = file.set_permissions(fs::Permissions::from_mode(0o600)) {
                    let _ = fs::remove_file(&tmp);
                    return Err(error);
                }
                return Ok((tmp, file));
            }
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists && attempts < 8 => {
                attempts += 1;
            }
            Err(error) => return Err(error),
        }
    }
}

#[cfg(test)]
#[path = "tests/storage.rs"]
mod tests;
