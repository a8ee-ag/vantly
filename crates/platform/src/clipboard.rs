//! Copying public text (public keys, fingerprints) to the clipboard.

use thiserror::Error;

/// Text from the clipboard library; the app shows it as the reason.
#[derive(Debug, Error, PartialEq, Eq)]
#[error("{0}")]
pub struct ClipboardError(pub String);

pub fn copy(text: &str) -> Result<(), ClipboardError> {
    let failed = |error: arboard::Error| ClipboardError(error.to_string());
    let mut clipboard = arboard::Clipboard::new().map_err(failed)?;
    clipboard.set_text(text).map_err(failed)
}
