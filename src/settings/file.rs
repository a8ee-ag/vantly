//! `settings.json`: the one plain file. A file this version can't read is
//! never written over.

use super::Settings;
use crate::{
    i18n::{Message, Text},
    storage::JsonFile,
};

pub fn settings_file() -> Option<JsonFile> {
    JsonFile::in_data_dir("settings.json", 1)
}

/// The saved settings, or why they can't be read. On an error the app runs on
/// defaults and shows it; `save` keeps the file untouched until it reads again.
pub fn load() -> Result<Settings, Message> {
    match settings_file() {
        Some(file) => load_from(&file),
        None => Ok(Settings::default()),
    }
}

pub(super) fn load_from(file: &JsonFile) -> Result<Settings, Message> {
    file.load_value::<Settings>()
        .map(|mut settings| {
            settings.terminal = settings.terminal.clamped();
            settings
        })
        .map_err(|error| Message::from(Text::SettingsUnreadable).with("reason", &error))
}

pub fn save(settings: &Settings) -> Result<(), Message> {
    let file = settings_file().ok_or_else(|| Message::from(Text::NoDataFolder))?;
    save_to(&file, settings)
}

/// Never over a file this version can't read (newer or damaged): it may hold
/// settings the user wants back. Fixing or deleting the file lifts this.
pub(super) fn save_to(file: &JsonFile, settings: &Settings) -> Result<(), Message> {
    load_from(file)?;
    file.save_value(settings).map_err(Message::from)
}
