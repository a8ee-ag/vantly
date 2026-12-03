//! Sealed blobs in the login keychain. Items are ciphertext only: the session
//! envelope is sealed by the Secure Enclave, SSH keys by the session key.

use thiserror::Error;

#[cfg(target_os = "macos")]
const SERVICE: &str = "vantly.v1";

/// Text from the keychain API; never contains the stored bytes.
#[derive(Debug, Error, PartialEq, Eq)]
#[error("{0}")]
pub struct KeychainError(pub String);

/// Generic-password items of service `vantly.v1`, one per account.
pub struct Keychain;

impl Keychain {
    pub fn put(&self, account: &str, sealed: &[u8]) -> Result<(), KeychainError> {
        imp::put(account, sealed)
    }

    /// `Ok(None)` when the item does not exist.
    pub fn get(&self, account: &str) -> Result<Option<Vec<u8>>, KeychainError> {
        imp::get(account)
    }

    /// Deleting a missing item is not an error.
    pub fn delete(&self, account: &str) -> Result<(), KeychainError> {
        imp::delete(account)
    }

    /// Every account of service `vantly.v1` that starts with `prefix`, read
    /// from the keychain itself (attributes only, never the stored bytes).
    /// Finds items no file names any more, e.g. keys left by a damaged list.
    pub fn accounts(&self, prefix: &str) -> Result<Vec<String>, KeychainError> {
        imp::accounts(prefix)
    }
}

#[cfg(target_os = "macos")]
mod imp {
    use super::{KeychainError, SERVICE};
    use security_framework::{
        item::{ItemClass, ItemSearchOptions, Limit, SearchResult},
        passwords::{
            PasswordOptions, delete_generic_password_options, generic_password,
            set_generic_password_options,
        },
    };
    use security_framework_sys::base::errSecItemNotFound;

    fn options(account: &str) -> PasswordOptions {
        let mut options = PasswordOptions::new_generic_password(SERVICE, account);
        // File-based keychain: works for unsigned builds, never syncs to iCloud.
        options.set_access_synchronized(Some(false));
        options
    }

    fn failed(error: security_framework::base::Error) -> KeychainError {
        KeychainError(error.to_string())
    }

    pub fn put(account: &str, sealed: &[u8]) -> Result<(), KeychainError> {
        set_generic_password_options(sealed, options(account)).map_err(failed)
    }

    pub fn get(account: &str) -> Result<Option<Vec<u8>>, KeychainError> {
        match generic_password(options(account)) {
            Ok(bytes) => Ok(Some(bytes)),
            Err(error) if error.code() == errSecItemNotFound => Ok(None),
            Err(error) => Err(failed(error)),
        }
    }

    pub fn delete(account: &str) -> Result<(), KeychainError> {
        match delete_generic_password_options(options(account)) {
            Ok(()) => Ok(()),
            Err(error) if error.code() == errSecItemNotFound => Ok(()),
            Err(error) => Err(failed(error)),
        }
    }

    pub fn accounts(prefix: &str) -> Result<Vec<String>, KeychainError> {
        let found = ItemSearchOptions::new()
            .class(ItemClass::generic_password())
            .service(SERVICE)
            .load_attributes(true)
            .limit(Limit::All)
            .search();
        let found = match found {
            Ok(found) => found,
            Err(error) if error.code() == errSecItemNotFound => return Ok(Vec::new()),
            Err(error) => return Err(failed(error)),
        };
        // `acct` is kSecAttrAccount in the attribute dictionary.
        Ok(found
            .iter()
            .filter_map(|item| match item {
                SearchResult::Dict(_) => item.simplify_dict()?.remove("acct"),
                _ => None,
            })
            .filter(|account| account.starts_with(prefix))
            .collect())
    }
}

#[cfg(not(target_os = "macos"))]
mod imp {
    use super::KeychainError;

    fn unsupported() -> KeychainError {
        KeychainError("only available on macOS".into())
    }

    pub fn put(_account: &str, _sealed: &[u8]) -> Result<(), KeychainError> {
        Err(unsupported())
    }

    pub fn get(_account: &str) -> Result<Option<Vec<u8>>, KeychainError> {
        Err(unsupported())
    }

    pub fn delete(_account: &str) -> Result<(), KeychainError> {
        Err(unsupported())
    }

    pub fn accounts(_prefix: &str) -> Result<Vec<String>, KeychainError> {
        Err(unsupported())
    }
}
