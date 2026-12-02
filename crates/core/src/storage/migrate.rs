//! Sealing the files written before encryption, right after unlock and
//! before anything reads them. Runs on every unlock; usually does nothing.

use super::{StoreError, write_private};
use std::{
    fs, io,
    os::unix::fs::PermissionsExt,
    path::{Path, PathBuf},
};
use vantly_secrets::{
    SealMark, SecretError, SecretStore, SessionKey, is_sealed_file, open_file, seal_file,
};

/// Everything about servers. `settings.json` (theme, language) stays plain.
pub const SEALED_FILES: [&str; 4] = [
    "servers.json",
    "keys.json",
    "forwards.json",
    "playbooks.json",
];

/// Which file failed and why; nothing after it was touched.
#[derive(Debug)]
pub struct MigrateError {
    /// `None`: the folder or the keychain mark, not one file.
    pub file: Option<&'static str>,
    pub error: StoreError,
}

fn read(path: &Path) -> Result<Option<Vec<u8>>, StoreError> {
    match fs::read(path) {
        Ok(raw) => Ok(Some(raw)),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(error.into()),
    }
}

/// Owner-only access for the folder and every file in it, settings included.
fn tighten(dir: &Path) -> io::Result<()> {
    if !dir.exists() {
        return Ok(());
    }
    fs::set_permissions(dir, fs::Permissions::from_mode(0o700))?;
    for entry in fs::read_dir(dir)? {
        let path = entry?.path();
        if path.is_file() {
            fs::set_permissions(&path, fs::Permissions::from_mode(0o600))?;
        }
    }
    Ok(())
}

/// Seals plain files in `dir` and returns the names it sealed now.
///
/// Once files were sealed (mark in the keychain, or any sealed file here), a
/// plain file is refused: it was put there from outside, and trusting it
/// would let anyone swap a server's pinned host key.
pub fn migrate(
    dir: &Path,
    session: &SessionKey,
    secrets: &dyn SecretStore,
) -> Result<Vec<&'static str>, MigrateError> {
    let failed = |file: &'static str, error| MigrateError {
        file: (!file.is_empty()).then_some(file),
        error,
    };
    tighten(dir).map_err(|error| failed("", error.into()))?;
    let mark = SealMark::new(secrets);
    let mut sealed_before = mark
        .is_set(session)
        .map_err(|error| failed("", StoreError::Secret(error)))?;
    let mut plain = Vec::new();
    for name in SEALED_FILES {
        match read(&dir.join(name)).map_err(|error| failed(name, error))? {
            Some(raw) if is_sealed_file(&raw) => sealed_before = true,
            Some(raw) => plain.push((name, raw)),
            None => {}
        }
    }
    if let Some((name, _)) = plain.first()
        && sealed_before
    {
        return Err(failed(name, StoreError::NotSealed));
    }

    let mut migrated = Vec::new();
    for (name, raw) in plain {
        seal_one(&dir.join(name), name, session, &raw).map_err(|error| failed(name, error))?;
        migrated.push(name);
    }
    if !sealed_before {
        mark.set(session)
            .map_err(|error| failed("", StoreError::Secret(error)))?;
    }
    Ok(migrated)
}

/// Replaces one plain file with its sealed copy, checking every step: the
/// copy must open back to the same bytes, and the disk must hold the copy.
/// On any failure the plain file stays as it was.
fn seal_one(
    path: &PathBuf,
    name: &str,
    session: &SessionKey,
    raw: &[u8],
) -> Result<(), StoreError> {
    // Only real JSON is sealed; a damaged file is reported, not hidden.
    serde_json::from_slice::<serde_json::Value>(raw)?;
    let sealed = seal_file(session, name, raw);
    let check = open_file(session, name, &sealed).map_err(|_| StoreError::Unreadable)?;
    if check.as_slice() != raw {
        return Err(StoreError::Unreadable);
    }
    write_private(path, &sealed)?;
    if fs::read(path)? != sealed {
        return Err(StoreError::Unreadable);
    }
    Ok(())
}

/// With a lost session key: the sealed files can never open again, so they
/// go with the mark. Plain files stay and are sealed on the next unlock.
pub fn forget_sealed(dir: &Path, secrets: &dyn SecretStore) -> Result<(), StoreError> {
    for name in SEALED_FILES {
        let path = dir.join(name);
        if read(&path)?.is_some_and(|raw| is_sealed_file(&raw)) {
            fs::remove_file(&path)?;
        }
    }
    SealMark::new(secrets).clear().map_err(StoreError::Secret)
}

impl From<SecretError> for StoreError {
    fn from(error: SecretError) -> Self {
        StoreError::Secret(error)
    }
}
