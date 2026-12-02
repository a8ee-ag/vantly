//! The session key: opened once per session by Touch ID, it encrypts every
//! private key in the keychain. Clones share one copy, wiped when the last goes.

use std::sync::Arc;
use zeroize::Zeroizing;

/// 32 random bytes; the bytes are only reachable inside this crate.
#[derive(Clone)]
pub struct SessionKey(Arc<Zeroizing<[u8; 32]>>);

impl SessionKey {
    pub fn generate() -> Self {
        let mut key = Zeroizing::new([0u8; 32]);
        getrandom::fill(key.as_mut()).expect("system random generator is unavailable");
        Self(Arc::new(key))
    }

    pub(crate) fn from_bytes(bytes: &[u8]) -> Option<Self> {
        let array: [u8; 32] = bytes.try_into().ok()?;
        Some(Self(Arc::new(Zeroizing::new(array))))
    }

    pub(crate) fn bytes(&self) -> &[u8; 32] {
        &self.0
    }
}
