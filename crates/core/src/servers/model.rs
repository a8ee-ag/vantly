//! A server the user added by hand. Secrets never live here: the SSH key is
//! referenced by id and stays in the system keychain.

use serde::{Deserialize, Serialize};
use thiserror::Error;
use vantly_i18n::{Message, Text};

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Server {
    pub id: String,
    pub name: String,
    pub host: String,
    pub port: u16,
    pub user: String,
    /// Production servers require typing the name before any changing action.
    pub production: bool,
    /// Library key used to sign in; `None` until one is chosen.
    #[serde(default)]
    pub key_id: Option<String>,
    /// SHA256 fingerprint of the host key confirmed by the user on first connect.
    #[serde(default)]
    pub host_key: Option<String>,
    /// Ansible groups (`web`, `db`): lowercase letters, digits and `_`.
    #[serde(default)]
    pub groups: Vec<String>,
}

/// Raw form input before validation.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ServerDraft {
    pub name: String,
    pub host: String,
    pub port: String,
    pub user: String,
    pub production: bool,
    pub key_id: Option<String>,
    pub host_key: Option<String>,
    /// Groups as typed: separated by commas or spaces.
    pub groups: String,
}

#[derive(Debug, Error, PartialEq, Eq)]
pub enum ServerError {
    #[error("invalid name")]
    EmptyName,
    #[error("invalid host")]
    InvalidHost,
    #[error("invalid port")]
    InvalidPort,
    #[error("invalid user")]
    InvalidUser,
    #[error("invalid group")]
    InvalidGroup,
}

impl From<&ServerError> for Message {
    fn from(error: &ServerError) -> Self {
        match error {
            ServerError::EmptyName => Text::InvalidName,
            ServerError::InvalidHost => Text::ServerInvalidHost,
            ServerError::InvalidPort => Text::ServerInvalidPort,
            ServerError::InvalidUser => Text::ServerInvalidUser,
            ServerError::InvalidGroup => Text::ServerInvalidGroup,
        }
        .into()
    }
}
vantly_i18n::owned_message!(ServerError);

const MAX_NAME: usize = 64;
const MAX_HOST: usize = 253;
const MAX_USER: usize = 64;
const MAX_GROUP: usize = 32;
const MAX_GROUPS: usize = 16;

/// A group name Ansible takes without warnings, and not one of its own
/// (`all`, `ungrouped`).
pub fn valid_group(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= MAX_GROUP
        && name
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_')
        && !name.starts_with(|c: char| c.is_ascii_digit())
        && name != "all"
        && name != "ungrouped"
}

/// Groups as typed (`web, db`), lowercased, without repeats.
pub fn parse_groups(text: &str) -> Result<Vec<String>, ServerError> {
    let mut groups: Vec<String> = Vec::new();
    for name in text.split([',', ' ', ';']).filter(|g| !g.is_empty()) {
        let name = name.to_lowercase();
        if !valid_group(&name) {
            return Err(ServerError::InvalidGroup);
        }
        if !groups.contains(&name) {
            groups.push(name);
        }
    }
    if groups.len() > MAX_GROUPS {
        return Err(ServerError::InvalidGroup);
    }
    Ok(groups)
}

impl ServerDraft {
    pub fn validate(&self, id: String) -> Result<Server, ServerError> {
        let name = self.name.trim();
        if name.is_empty() || name.chars().count() > MAX_NAME || name.chars().any(char::is_control)
        {
            return Err(ServerError::EmptyName);
        }
        let host = self.host.trim().trim_end_matches('.').to_ascii_lowercase();
        if !valid_host(&host) {
            return Err(ServerError::InvalidHost);
        }
        let port = match self.port.trim() {
            "" => 22,
            value => value
                .parse::<u16>()
                .ok()
                .filter(|port| *port > 0)
                .ok_or(ServerError::InvalidPort)?,
        };
        let user = self.user.trim();
        if user.is_empty()
            || user.len() > MAX_USER
            || user
                .chars()
                .any(|c| c.is_whitespace() || c.is_control() || c == '@')
        {
            return Err(ServerError::InvalidUser);
        }
        let groups = parse_groups(&self.groups)?;
        Ok(Server {
            id,
            name: name.to_owned(),
            host,
            port,
            user: user.to_owned(),
            production: self.production,
            key_id: self.key_id.clone(),
            host_key: self.host_key.clone(),
            groups,
        })
    }
}

impl From<&Server> for ServerDraft {
    fn from(server: &Server) -> Self {
        Self {
            name: server.name.clone(),
            host: server.host.clone(),
            port: server.port.to_string(),
            user: server.user.clone(),
            production: server.production,
            key_id: server.key_id.clone(),
            host_key: server.host_key.clone(),
            groups: server.groups.join(", "),
        }
    }
}

/// A DNS name or an IP literal; IPv6 may be written in brackets.
fn valid_host(host: &str) -> bool {
    if host.is_empty() || host.len() > MAX_HOST {
        return false;
    }
    let bare = host
        .strip_prefix('[')
        .and_then(|h| h.strip_suffix(']'))
        .unwrap_or(host);
    if bare.parse::<std::net::IpAddr>().is_ok() {
        return true;
    }
    host.split('.').all(|label| {
        !label.is_empty()
            && label.len() <= 63
            && !label.starts_with('-')
            && !label.ends_with('-')
            && label.chars().all(|c| c.is_ascii_alphanumeric() || c == '-')
    })
}

/// Puts servers in the order of `ids` (from a drag on screen). Servers it
/// does not name keep their relative order at the end. Returns whether
/// anything moved.
pub fn apply_order(list: &mut [Server], ids: &[String]) -> bool {
    let rank = |server: &Server| {
        ids.iter()
            .position(|id| *id == server.id)
            .unwrap_or(usize::MAX)
    };
    let before: Vec<String> = list.iter().map(|s| s.id.clone()).collect();
    list.sort_by_key(rank);
    list.iter().map(|s| &s.id).ne(before.iter())
}

const MAX_ID: usize = 64;

/// Ids name threads (`metrics-<id>`, `forward-<id>`, `shell-<id>`): ASCII
/// letters, digits, `-` and `_` only, so no `\0` can make
/// `thread::Builder::name` panic.
pub fn valid_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= MAX_ID
        && id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
}

/// Why a server read from disk is refused.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EntryProblem {
    Id,
    DuplicateId,
    Host,
    Port,
    User,
    Group,
}

impl From<EntryProblem> for Message {
    fn from(problem: EntryProblem) -> Self {
        match problem {
            EntryProblem::Id => Text::ServerEntryBadId,
            EntryProblem::DuplicateId => Text::ServerEntryDuplicateId,
            EntryProblem::Host => Text::ServerEntryBadHost,
            EntryProblem::Port => Text::ServerEntryBadPort,
            EntryProblem::User => Text::ServerEntryBadUser,
            EntryProblem::Group => Text::ServerEntryBadGroup,
        }
        .into()
    }
}

fn clean(text: &str, max: usize) -> bool {
    !text.is_empty()
        && text.len() <= max
        && !text.chars().any(|c| c.is_whitespace() || c.is_control())
}

/// Checks a list read from disk, which the form never saw: the first broken
/// entry (0-based) and what is wrong with it. Lenient where older versions
/// were, strict where the rest of the app relies on it (ids name threads).
pub fn check_list(servers: &[Server]) -> Result<(), (usize, EntryProblem)> {
    let mut ids = std::collections::HashSet::new();
    for (index, server) in servers.iter().enumerate() {
        let problem = if !valid_id(&server.id) {
            Some(EntryProblem::Id)
        } else if !ids.insert(server.id.as_str()) {
            Some(EntryProblem::DuplicateId)
        } else if !clean(&server.host, MAX_HOST + 2) {
            Some(EntryProblem::Host)
        } else if server.port == 0 {
            Some(EntryProblem::Port)
        } else if !clean(&server.user, MAX_USER) {
            Some(EntryProblem::User)
        } else if server.groups.len() > MAX_GROUPS || !server.groups.iter().all(|g| valid_group(g))
        {
            Some(EntryProblem::Group)
        } else {
            None
        };
        if let Some(problem) = problem {
            return Err((index, problem));
        }
    }
    Ok(())
}

/// Random identifier for a new server; stable across renames.
pub fn new_id() -> String {
    let mut bytes = [0u8; 16];
    getrandom::fill(&mut bytes).expect("system random generator is unavailable");
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}
