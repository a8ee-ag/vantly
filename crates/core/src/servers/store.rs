//! The server list on disk: addresses, key ids and pinned host keys, sealed
//! with the session key so they can be neither read nor swapped.

use super::{Server, model::check_list};
use crate::storage::{JsonFile, StoreError};
use vantly_i18n::{Message, Text};
use vantly_secrets::SessionKey;

const VERSION: u32 = 1;

pub struct ServerStore(JsonFile);

impl ServerStore {
    /// `~/Library/Application Support/vantly/servers.json` on macOS, sealed.
    pub fn default_location(session: &SessionKey) -> Option<Self> {
        JsonFile::sealed_in_data_dir("servers.json", VERSION, session).map(Self)
    }

    pub fn at(path: std::path::PathBuf, session: &SessionKey) -> Self {
        Self(JsonFile::at(path, VERSION).sealed(session))
    }

    pub fn path(&self) -> &std::path::Path {
        self.0.path()
    }

    /// A list with a broken entry is refused whole, never trimmed: the app
    /// keeps saving off while the load failed, so nothing is lost.
    pub fn load(&self) -> Result<Vec<Server>, StoreError> {
        let servers: Vec<Server> = self.0.load()?;
        check_list(&servers).map_err(|(index, problem)| {
            StoreError::Invalid(
                Message::from(Text::ServerListInvalid)
                    .with("number", index + 1)
                    .with("reason", problem),
            )
        })?;
        Ok(servers)
    }

    pub fn save(&self, servers: &[Server]) -> Result<(), StoreError> {
        self.0.save(servers)
    }
}
