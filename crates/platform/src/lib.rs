//! Operating-system services behind small interfaces: Secure Enclave, keychain,
//! screen-lock notifications, clipboard and locale are macOS only so far;
//! private files work on Windows too.
//!
//! This is the workspace's only crate with `unsafe` (Objective-C and Swift FFI),
//! so it stays small and knows nothing about the app. Everything public is
//! listed here; the modules themselves are private.

#![deny(unsafe_op_in_unsafe_fn)]

mod blocking;
mod clipboard;
mod enclave;
mod keychain;
mod locale;
pub mod private;
mod screen;

pub use blocking::blocking;
pub use clipboard::{ClipboardError, copy};
pub use enclave::{Enclave, EnclaveError, confirm_user};
pub use keychain::{Keychain, KeychainError};
pub use locale::preferred_language;
pub use screen::ScreenWatch;
