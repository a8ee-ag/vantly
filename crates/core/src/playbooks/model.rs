//! One playbook: a name and its YAML text. The text is checked for size and
//! for being text only; whether it is a valid playbook is for
//! `ansible-playbook --syntax-check` to say.

use crate::servers::valid_id;
use serde::{Deserialize, Serialize};
use thiserror::Error;
use vantly_i18n::{Message, Text};

/// Characters in a name.
pub const MAX_NAME: usize = 100;
/// Bytes of YAML: real playbooks are a few kilobytes.
pub const MAX_TEXT: usize = 1024 * 1024;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Playbook {
    pub id: String,
    pub name: String,
    pub text: String,
    /// Seconds since 1970 of the last save; 0 when unknown.
    #[serde(default)]
    pub updated: u64,
}

#[derive(Clone, Debug, PartialEq, Eq, Error)]
pub enum PlaybookError {
    #[error("the name is empty, too long or has control characters")]
    Name,
    #[error("the playbook is empty")]
    Empty,
    #[error("the playbook is larger than {MAX_TEXT} bytes")]
    TooLarge,
    /// Binary data or text in another encoding.
    #[error("the file is not UTF-8 text")]
    NotText,
    #[error("a bad or repeated id in the list")]
    Id,
    #[error("{0}")]
    Io(String),
}

impl From<&PlaybookError> for Message {
    fn from(error: &PlaybookError) -> Self {
        match error {
            PlaybookError::Name => Message::from(Text::PlaybookBadName).with("max", MAX_NAME),
            PlaybookError::Empty => Text::PlaybookEmpty.into(),
            PlaybookError::TooLarge => {
                Message::from(Text::PlaybookTooLarge).with("max", MAX_TEXT / 1024)
            }
            PlaybookError::NotText => Text::PlaybookNotText.into(),
            PlaybookError::Id => Text::PlaybookBadId.into(),
            PlaybookError::Io(reason) => {
                Message::from(Text::PlaybookIo).with("reason", reason.as_str())
            }
        }
    }
}
vantly_i18n::owned_message!(PlaybookError);

/// A name as typed, trimmed; or why it is refused.
pub fn check_name(name: &str) -> Result<String, PlaybookError> {
    let name = name.trim();
    if name.is_empty() || name.chars().count() > MAX_NAME || name.chars().any(char::is_control) {
        return Err(PlaybookError::Name);
    }
    Ok(name.to_owned())
}

/// Tabs are allowed (YAML refuses them itself, with a better message);
/// other control characters, except line breaks, mean it is not a text.
pub fn check_text(text: &str) -> Result<(), PlaybookError> {
    if text.len() > MAX_TEXT {
        return Err(PlaybookError::TooLarge);
    }
    if text.trim().is_empty() {
        return Err(PlaybookError::Empty);
    }
    if text
        .chars()
        .any(|c| c.is_control() && !matches!(c, '\n' | '\r' | '\t'))
    {
        return Err(PlaybookError::NotText);
    }
    Ok(())
}

/// A list read from disk: the first broken entry and why.
pub fn check_playbooks(list: &[Playbook]) -> Result<(), (usize, PlaybookError)> {
    let mut ids = std::collections::HashSet::new();
    for (index, playbook) in list.iter().enumerate() {
        if !valid_id(&playbook.id) || !ids.insert(playbook.id.as_str()) {
            return Err((index, PlaybookError::Id));
        }
        check_name(&playbook.name).map_err(|e| (index, e))?;
        check_text(&playbook.text).map_err(|e| (index, e))?;
    }
    Ok(())
}

/// `name`, or `name (2)`, `name (3)`… when the list already has it, so an
/// import never hides an existing playbook.
pub fn unique_name(list: &[Playbook], name: &str) -> String {
    let taken = |candidate: &str| list.iter().any(|p| p.name == candidate);
    if !taken(name) {
        return name.to_owned();
    }
    (2..)
        .map(|n| format!("{name} ({n})"))
        .find(|candidate| !taken(candidate))
        .unwrap_or_else(|| name.to_owned())
}
