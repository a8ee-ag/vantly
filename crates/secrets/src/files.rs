//! App data files sealed with the session key: unreadable and tamper-evident
//! without Touch ID. The file name is bound in, so files cannot be swapped.

use crate::{
    seal,
    session_key::SessionKey,
    store::{SecretError, SecretStore},
};
use zeroize::Zeroizing;

/// First bytes of a sealed file; plain JSON starts with `{`.
const MAGIC: &[u8] = b"vantly-sealed-v1\n";
const DOMAIN: &str = "vantly.file.v1:";
/// Keychain account of the "data files are sealed" mark.
const MARK_ACCOUNT: &str = "files-sealed";
const MARK: &[u8] = b"v1";

fn aad(name: &str) -> Vec<u8> {
    format!("{DOMAIN}{name}").into_bytes()
}

pub fn is_sealed_file(data: &[u8]) -> bool {
    data.starts_with(MAGIC)
}

/// `name` is the file name (`servers.json`): the same name must open it.
pub fn seal_file(session: &SessionKey, name: &str, plaintext: &[u8]) -> Vec<u8> {
    [MAGIC, &seal::seal_with(session, &aad(name), plaintext)].concat()
}

pub fn open_file(
    session: &SessionKey,
    name: &str,
    data: &[u8],
) -> Result<Zeroizing<Vec<u8>>, SecretError> {
    let sealed = data.strip_prefix(MAGIC).ok_or(SecretError::Corrupt)?;
    seal::open_with(session, &aad(name), sealed)
}

/// Remembers in the keychain that the data files were sealed, so a plain file
/// that shows up later is refused instead of being trusted and re-sealed.
pub struct SealMark<'a> {
    store: &'a dyn SecretStore,
}

impl<'a> SealMark<'a> {
    pub fn new(store: &'a dyn SecretStore) -> Self {
        Self { store }
    }

    /// An existing mark that does not open with this session key is `Corrupt`.
    pub fn is_set(&self, session: &SessionKey) -> Result<bool, SecretError> {
        match self.store.get(MARK_ACCOUNT)? {
            None => Ok(false),
            Some(sealed) => {
                let mark = seal::open_with(session, &aad(MARK_ACCOUNT), &sealed)?;
                Ok(mark.as_slice() == MARK)
            }
        }
    }

    pub fn set(&self, session: &SessionKey) -> Result<(), SecretError> {
        let sealed = seal::seal_with(session, &aad(MARK_ACCOUNT), MARK);
        self.store.put(MARK_ACCOUNT, &sealed)
    }

    /// Used with a lost session key, together with removing the sealed files.
    pub fn clear(&self) -> Result<(), SecretError> {
        self.store.delete(MARK_ACCOUNT)
    }
}
