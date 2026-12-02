//! Where sealed blobs live: the macOS keychain, or memory in tests.

use thiserror::Error;
use vantly_platform::{Keychain, KeychainError};

#[derive(Debug, Error, PartialEq, Eq)]
pub enum SecretError {
    #[error("could not decrypt the key")]
    Corrupt,
    #[error("keychain: {0}")]
    Keychain(String),
    #[error("the key is not in the keychain")]
    Missing,
}

/// Holds ciphertext only; nothing stored here is readable without the session key.
pub trait SecretStore {
    fn put(&self, account: &str, sealed: &[u8]) -> Result<(), SecretError>;
    fn get(&self, account: &str) -> Result<Option<Vec<u8>>, SecretError>;
    fn delete(&self, account: &str) -> Result<(), SecretError>;
}

fn failed(error: KeychainError) -> SecretError {
    SecretError::Keychain(error.0)
}

impl SecretStore for Keychain {
    fn put(&self, account: &str, sealed: &[u8]) -> Result<(), SecretError> {
        Keychain::put(self, account, sealed).map_err(failed)
    }

    fn get(&self, account: &str) -> Result<Option<Vec<u8>>, SecretError> {
        Keychain::get(self, account).map_err(failed)
    }

    fn delete(&self, account: &str) -> Result<(), SecretError> {
        Keychain::delete(self, account).map_err(failed)
    }
}

/// In-memory store for tests.
#[derive(Default)]
pub struct MemorySecrets(std::cell::RefCell<std::collections::HashMap<String, Vec<u8>>>);

impl SecretStore for MemorySecrets {
    fn put(&self, account: &str, sealed: &[u8]) -> Result<(), SecretError> {
        self.0
            .borrow_mut()
            .insert(account.to_owned(), sealed.to_vec());
        Ok(())
    }

    fn get(&self, account: &str) -> Result<Option<Vec<u8>>, SecretError> {
        Ok(self.0.borrow().get(account).cloned())
    }

    fn delete(&self, account: &str) -> Result<(), SecretError> {
        self.0.borrow_mut().remove(account);
        Ok(())
    }
}
