//! The interface language and how a message turns into its text.

use crate::{Message, Plural, Text, interpolate};
use serde::{Deserialize, Serialize};
use vantly_platform::preferred_language;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Language {
    #[serde(rename = "ru")]
    Russian,
    #[serde(rename = "en")]
    English,
}

impl Language {
    /// Russian for any "ru…" tag, English otherwise.
    pub fn from_tag(tag: Option<&str>) -> Self {
        match tag {
            Some(tag) if tag.to_ascii_lowercase().starts_with("ru") => Self::Russian,
            _ => Self::English,
        }
    }

    pub fn system() -> Self {
        Self::from_tag(preferred_language().as_deref())
    }

    /// Each language names itself, so it can be found when the UI is foreign.
    pub fn native_name(self) -> &'static str {
        match self {
            Self::Russian => "Русский",
            Self::English => "English",
        }
    }

    pub fn text(self, key: Text) -> &'static str {
        let (ru, en) = key.translations();
        match self {
            Self::Russian => ru,
            Self::English => en,
        }
    }

    pub fn render(self, message: &Message) -> String {
        match message {
            Message::Raw(text) => text.clone(),
            Message::Count(count, noun) => format!("{count} {}", self.plural(*count, *noun)),
            Message::Text(key, values) => {
                let rendered: Vec<(&str, String)> = values
                    .iter()
                    .map(|(name, value)| (*name, self.render(value)))
                    .collect();
                interpolate(self.text(*key), &rendered)
            }
        }
    }

    pub fn plural(self, count: u64, noun: Plural) -> &'static str {
        let (ru, en) = noun.forms();
        match self {
            Self::English if count == 1 => en[0],
            Self::English => en[1],
            Self::Russian => match (count % 10, count % 100) {
                (1, r) if r != 11 => ru[0],
                (2..=4, r) if !(12..=14).contains(&r) => ru[1],
                _ => ru[2],
            },
        }
    }
}
