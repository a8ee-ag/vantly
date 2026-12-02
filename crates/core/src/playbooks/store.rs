//! `playbooks.json`, sealed with the session key like the server list: a
//! playbook shows how the servers are built, and may name users and paths.

use super::{Playbook, check_playbooks};
use crate::storage::{JsonFile, StoreError};
use vantly_i18n::{Message, Text};
use vantly_secrets::SessionKey;

const VERSION: u32 = 1;

pub fn playbooks_file(session: &SessionKey) -> Option<JsonFile> {
    JsonFile::sealed_in_data_dir("playbooks.json", VERSION, session)
}

pub struct PlaybookStore(JsonFile);

impl PlaybookStore {
    pub fn default_location(session: &SessionKey) -> Option<Self> {
        playbooks_file(session).map(Self)
    }

    pub fn at(path: std::path::PathBuf, session: &SessionKey) -> Self {
        Self(JsonFile::at(path, VERSION).sealed(session))
    }

    /// A list with a broken entry is refused whole, never trimmed.
    pub fn load(&self) -> Result<Vec<Playbook>, StoreError> {
        let list: Vec<Playbook> = self.0.load()?;
        check_playbooks(&list).map_err(|(index, problem)| {
            StoreError::Invalid(
                Message::from(Text::PlaybookListInvalid)
                    .with("number", index + 1)
                    .with("reason", Message::from(&problem)),
            )
        })?;
        Ok(list)
    }

    pub fn save(&self, list: &[Playbook]) -> Result<(), StoreError> {
        self.0.save(list)
    }
}
