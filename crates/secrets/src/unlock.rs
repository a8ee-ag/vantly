//! Opening the session key with the Secure Enclave (Touch ID or the macOS password).

use crate::{
    session_key::SessionKey,
    store::{SecretError, SecretStore},
};
use thiserror::Error;
use vantly_platform::{Enclave, EnclaveError};
use zeroize::Zeroizing;

/// Keychain account of the session key sealed by the Secure Enclave.
pub(crate) const ENVELOPE_ACCOUNT: &str = "session-envelope";

#[derive(Debug, Error, PartialEq, Eq)]
pub enum UnlockError {
    #[error("no Secure Enclave on this Mac")]
    Unavailable,
    #[error("unlock denied: {0}")]
    Denied(EnclaveError),
    #[error(transparent)]
    Secret(#[from] SecretError),
    #[error("the saved session key is damaged")]
    Corrupt,
    #[error("the session key is gone from the keychain")]
    Lost,
}

/// Secure Enclave sealing; tests substitute a fake.
pub trait Sealer: Send + Sync {
    fn available(&self) -> bool;
    fn seal(&self, data: &[u8]) -> Result<Vec<u8>, EnclaveError>;
    /// Shows the system prompt (Touch ID or password) before releasing data.
    fn open(&self, envelope: &[u8], reason: &str) -> Result<Zeroizing<Vec<u8>>, EnclaveError>;
}

impl Sealer for Enclave {
    fn available(&self) -> bool {
        Enclave::available()
    }

    fn seal(&self, data: &[u8]) -> Result<Vec<u8>, EnclaveError> {
        Enclave::seal(data, ENVELOPE_ACCOUNT)
    }

    fn open(&self, envelope: &[u8], reason: &str) -> Result<Zeroizing<Vec<u8>>, EnclaveError> {
        Enclave::open(envelope, ENVELOPE_ACCOUNT, reason)
    }
}

/// Opens the session key; on first run creates one and proves it opens
/// (which also asks for the user) before anything is sealed with it.
/// `reason` is shown in the system prompt, in the interface language.
pub fn unlock(
    sealer: &dyn Sealer,
    secrets: &dyn SecretStore,
    has_keys: bool,
    reason: &str,
) -> Result<SessionKey, UnlockError> {
    if !sealer.available() {
        return Err(UnlockError::Unavailable);
    }
    if let Some(envelope) = secrets.get(ENVELOPE_ACCOUNT)? {
        let bytes = sealer
            .open(&envelope, reason)
            .map_err(UnlockError::Denied)?;
        return SessionKey::from_bytes(&bytes).ok_or(UnlockError::Corrupt);
    }
    if has_keys {
        // A fresh session key could not open the existing sealed keys.
        return Err(UnlockError::Lost);
    }
    let key = SessionKey::generate();
    let envelope = sealer.seal(key.bytes()).map_err(UnlockError::Denied)?;
    let check = sealer
        .open(&envelope, reason)
        .map_err(UnlockError::Denied)?;
    if check.as_slice() != key.bytes() {
        return Err(UnlockError::Corrupt);
    }
    secrets.put(ENVELOPE_ACCOUNT, &envelope)?;
    Ok(key)
}
