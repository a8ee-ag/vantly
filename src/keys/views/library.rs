//! Library access for the dialogs. Import, generation and removal run off
//! the UI thread: a passphrase KDF and keychain calls may take a while.

use crate::{
    i18n::{Message, Text},
    keys::{KeyLibrary, LibraryError},
    storage::JsonFile,
};
use dioxus::prelude::*;
use vantly_platform::{Keychain, blocking, copy as copy_to_clipboard};

pub(super) fn with_library<T>(
    file: &Option<JsonFile>,
    action: impl FnOnce(&KeyLibrary) -> Result<T, LibraryError>,
) -> Result<T, Message> {
    let file = file.as_ref().ok_or(Message::from(Text::NoDataFolder))?;
    action(&KeyLibrary {
        file,
        secrets: &Keychain,
    })
    .map_err(Message::from)
}

/// Runs a library action on a worker thread; the UI stays responsive.
pub(super) async fn with_library_off_thread<T: Send + 'static>(
    file: Option<JsonFile>,
    action: impl FnOnce(&KeyLibrary) -> Result<T, LibraryError> + Send + 'static,
) -> Result<T, Message> {
    blocking(move || with_library(&file, action))
        .await
        .unwrap_or_else(|| Err(Text::KeyActionInterrupted.into()))
}

pub(super) fn copy(text: &str, mut notice: Signal<Option<Message>>) {
    notice.set(Some(match copy_to_clipboard(text) {
        Ok(()) => Text::PublicKeyCopied.into(),
        Err(error) => Message::from(Text::CopyFailed).with("reason", error.0),
    }));
}
