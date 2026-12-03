//! Private SSH keys and the session key that protects them.
//!
//! Key material never leaves this crate. Callers get public facts (`KeyInfo`),
//! opaque handles (`SessionKey`, `Material`) and a `KeySigner` that answers
//! "sign this" with a signature, like ssh-agent. None of these types expose
//! bytes, implement `Debug` or serialize.
//!
//! Everything public is listed here; the modules themselves are private.

#![forbid(unsafe_code)]

#[cfg(unix)]
mod agent;
#[cfg(not(unix))]
#[path = "agent_none.rs"]
mod agent;
mod files;
mod keyring;
mod material;
mod seal;
mod session_key;
mod signer;
mod store;
mod unlock;

pub use agent::{Agent, AgentError};
pub use files::{SealMark, is_sealed_file, open_file, seal_file};
pub use keyring::Keyring;
pub use material::{
    KeyError, KeyInfo, KeyLimit, MAX_KDF_ROUNDS, MAX_KEY_TEXT, Material, check_key_limits,
    generate_key, parse_key,
};
pub use session_key::SessionKey;
pub use signer::{KeySigner, SignError};
pub use store::{MemorySecrets, SecretError, SecretStore};
pub use unlock::{Sealer, UnlockError, unlock};

#[cfg(all(test, unix))]
#[path = "tests/agent.rs"]
mod agent_tests;
#[cfg(test)]
#[path = "tests/files.rs"]
mod files_tests;
#[cfg(test)]
#[path = "tests/material.rs"]
mod material_tests;
#[cfg(test)]
#[path = "tests/seal.rs"]
mod seal_tests;
#[cfg(test)]
#[path = "tests/signer.rs"]
mod signer_tests;
#[cfg(test)]
#[path = "tests/unlock.rs"]
mod unlock_tests;
