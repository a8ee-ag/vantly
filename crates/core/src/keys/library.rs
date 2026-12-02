//! The key library: names and fingerprints on disk, sealed private keys in the keychain.

use crate::{
    servers::{Server, new_id},
    storage::{JsonFile, StoreError},
};
use serde::{Deserialize, Serialize};
use std::{io, path::Path};
use thiserror::Error;
use vantly_i18n::{Message, Text};
use vantly_secrets::{
    KeyError, Keyring, Material, SecretError, SecretStore, SessionKey, generate_key, parse_key,
};

const VERSION: u32 = 1;

/// Keychain account of the session key's envelope (as in `vantly_secrets`).
const ENVELOPE_ACCOUNT: &str = "session-envelope";
/// Keychain accounts of sealed private keys: `ssh-key:<id>` (as in `vantly_secrets::Keyring`).
const KEY_ACCOUNT_PREFIX: &str = "ssh-key:";

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Origin {
    Imported,
    Generated,
}

/// Public facts about a key; the private part is only in the keychain.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct KeyEntry {
    pub id: String,
    pub name: String,
    pub algorithm: String,
    pub fingerprint: String,
    pub public_openssh: String,
    pub origin: Origin,
    pub created_at: u64,
}

#[derive(Debug, Error)]
pub enum LibraryError {
    #[error(transparent)]
    Key(#[from] KeyError),
    #[error(transparent)]
    Secret(#[from] SecretError),
    #[error(transparent)]
    Store(#[from] StoreError),
    #[error("invalid key name")]
    InvalidName,
    #[error("the key is already in the library as {0}")]
    Duplicate(String),
    #[error("servers use the key: {0}")]
    InUse(String),
    /// Asked again right before deleting, the keychain has the session key.
    #[error("the session key is in the keychain again")]
    SessionKeyFound,
}

impl From<&LibraryError> for Message {
    fn from(error: &LibraryError) -> Self {
        match error {
            LibraryError::Key(error) => error.into(),
            LibraryError::Secret(error) => error.into(),
            LibraryError::Store(error) => error.into(),
            LibraryError::InvalidName => Text::KeyNameInvalid.into(),
            LibraryError::Duplicate(name) => {
                Message::from(Text::KeyDuplicate).with("name", name.as_str())
            }
            LibraryError::InUse(servers) => {
                Message::from(Text::KeyInUse).with("servers", servers.as_str())
            }
            LibraryError::SessionKeyFound => Text::SessionKeyFound.into(),
        }
    }
}
vantly_i18n::owned_message!(LibraryError);

pub struct KeyLibrary<'a> {
    pub file: &'a JsonFile,
    pub secrets: &'a dyn SecretStore,
}

/// `keys.json`, sealed with the session key.
pub fn library_file(session: &SessionKey) -> Option<JsonFile> {
    JsonFile::sealed_in_data_dir("keys.json", VERSION, session)
}

/// With a lost session key nothing sealed opens again, so all of it goes.
///
/// `accounts` are all the app's keychain accounts, listed by the caller just
/// before (`Keychain::accounts("")`): every `ssh-key:*` item goes, including
/// ones no list names any more (a sealed, damaged or missing `keys.json`).
/// A plain list from before encryption is emptied too, even when damaged.
pub fn forget_lost(secrets: &dyn SecretStore, accounts: &[String]) -> Result<(), LibraryError> {
    forget_lost_in(crate::storage::data_dir().as_deref(), secrets, accounts)
}

pub(super) fn forget_lost_in(
    dir: Option<&Path>,
    secrets: &dyn SecretStore,
    accounts: &[String],
) -> Result<(), LibraryError> {
    // Unlock saw no session key. If that was a passing "not found" from the
    // keychain, deleting now would throw away keys that still open: ask again.
    if accounts.iter().any(|account| account == ENVELOPE_ACCOUNT)
        || secrets.get(ENVELOPE_ACCOUNT)?.is_some()
    {
        return Err(LibraryError::SessionKeyFound);
    }
    let mut ids: Vec<String> = accounts
        .iter()
        .filter_map(|account| account.strip_prefix(KEY_ACCOUNT_PREFIX))
        .map(str::to_owned)
        .collect();
    let plain = dir
        .map(|dir| JsonFile::at(dir.join("keys.json"), VERSION))
        .filter(|file| {
            std::fs::read(file.path()).is_ok_and(|raw| !vantly_secrets::is_sealed_file(&raw))
        });
    if let Some(file) = &plain
        && let Ok(entries) = file.load::<KeyEntry>()
    {
        ids.extend(entries.into_iter().map(|entry| entry.id));
    }
    // Secrets first: if one fails, the list still names it for the next try.
    let keyring = Keyring::new(secrets);
    for id in &ids {
        keyring.delete(id)?;
    }
    if let Some(file) = &plain {
        file.save::<KeyEntry>(&[])?;
    }
    if let Some(dir) = dir {
        crate::storage::forget_sealed(dir, secrets)?;
    }
    Ok(())
}

/// Before unlock: were keys ever added? A sealed list counts as yes, since it
/// can't be opened yet; this tells a lost session key from a first run.
/// A list that can't be read is an error, never "no keys": that answer would
/// make a new session key and strand the old keys.
pub fn has_saved_keys() -> Result<bool, StoreError> {
    match crate::storage::data_dir() {
        Some(dir) => has_saved_keys_in(&dir),
        None => Ok(false),
    }
}

pub(super) fn has_saved_keys_in(dir: &Path) -> Result<bool, StoreError> {
    let file = JsonFile::at(dir.join("keys.json"), VERSION);
    match std::fs::read(file.path()) {
        Ok(raw) if vantly_secrets::is_sealed_file(&raw) => Ok(true),
        Ok(_) => Ok(!file.load::<KeyEntry>()?.is_empty()),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(false),
        Err(error) => Err(error.into()),
    }
}

fn valid_name(name: &str) -> Result<String, LibraryError> {
    let name = name.trim();
    if name.is_empty() || name.chars().count() > 64 || name.chars().any(char::is_control) {
        return Err(LibraryError::InvalidName);
    }
    Ok(name.to_owned())
}

fn unix_now() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

impl KeyLibrary<'_> {
    pub fn entries(&self) -> Result<Vec<KeyEntry>, LibraryError> {
        Ok(self.file.load()?)
    }

    pub fn import(
        &self,
        session: &SessionKey,
        name: &str,
        text: &str,
        passphrase: Option<&str>,
    ) -> Result<KeyEntry, LibraryError> {
        let name = valid_name(name)?;
        let material = parse_key(text, passphrase)?;
        self.add(session, name, material, Origin::Imported)
    }

    pub fn generate(&self, session: &SessionKey, name: &str) -> Result<KeyEntry, LibraryError> {
        let name = valid_name(name)?;
        let material = generate_key(&format!("vantly {name}"));
        self.add(session, name, material, Origin::Generated)
    }

    fn add(
        &self,
        session: &SessionKey,
        name: String,
        material: Material,
        origin: Origin,
    ) -> Result<KeyEntry, LibraryError> {
        let mut entries = self.entries()?;
        let info = material.info();
        if let Some(existing) = entries.iter().find(|e| e.fingerprint == info.fingerprint) {
            return Err(LibraryError::Duplicate(existing.name.clone()));
        }
        let entry = KeyEntry {
            id: new_id(),
            name,
            algorithm: info.algorithm.clone(),
            fingerprint: info.fingerprint.clone(),
            public_openssh: info.public_openssh.clone(),
            origin,
            created_at: unix_now(),
        };
        // Secret first: a listed key always has its private part.
        let keyring = Keyring::new(self.secrets);
        keyring.store(session, &entry.id, material)?;
        entries.push(entry.clone());
        if let Err(error) = self.file.save(&entries) {
            let _ = keyring.delete(&entry.id);
            return Err(error.into());
        }
        Ok(entry)
    }

    pub fn rename(&self, id: &str, name: &str) -> Result<(), LibraryError> {
        let name = valid_name(name)?;
        let mut entries = self.entries()?;
        if let Some(entry) = entries.iter_mut().find(|e| e.id == id) {
            entry.name = name;
        }
        Ok(self.file.save(&entries)?)
    }

    /// Refuses while any server still signs in with the key.
    pub fn remove(&self, id: &str, servers: &[Server]) -> Result<(), LibraryError> {
        let users: Vec<&str> = servers
            .iter()
            .filter(|s| s.key_id.as_deref() == Some(id))
            .map(|s| s.name.as_str())
            .collect();
        if !users.is_empty() {
            return Err(LibraryError::InUse(users.join(", ")));
        }
        let entries: Vec<KeyEntry> = self.entries()?.into_iter().filter(|e| e.id != id).collect();
        // Listing first: a half-removed key never shows up without its secret.
        self.file.save(&entries)?;
        Keyring::new(self.secrets).delete(id)?;
        Ok(())
    }

    /// Forgets every key: used when the session key is lost and sealed keys can't be opened.
    pub fn reset(&self) -> Result<(), LibraryError> {
        let keyring = Keyring::new(self.secrets);
        for entry in self.entries()? {
            keyring.delete(&entry.id)?;
        }
        Ok(self.file.save::<KeyEntry>(&[])?)
    }
}
