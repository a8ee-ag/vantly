use super::{
    ByteView, Language, LockSettings, OverviewArt, TerminalLayout, Theme, parse_color, text_on,
};
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Settings {
    /// `None` until chosen: the macOS language.
    #[serde(default)]
    pub language: Option<Language>,
    /// `None` until chosen: the macOS appearance, following it live.
    #[serde(default)]
    pub theme: Option<Theme>,
    /// Seconds between metric readings; one of `POLL_CHOICES`.
    #[serde(default)]
    pub poll_seconds: Option<u64>,
    #[serde(default)]
    pub terminal: TerminalLayout,
    #[serde(default)]
    pub overview_art: OverviewArt,
    /// `None` means on: falling symbols when the language changes.
    #[serde(default)]
    pub language_animation: Option<bool>,
    #[serde(default)]
    pub lock: LockSettings,
    /// `#rrggbb`; `None` is the built-in blue (lighter in the dark theme).
    #[serde(default)]
    pub accent: Option<String>,
    /// The listener's byte window.
    #[serde(default)]
    pub byte_view: ByteView,
    /// `None` means shown: the data inspector next to the dump.
    #[serde(default)]
    pub byte_inspector: Option<bool>,
    /// `None` means shown: the playbooks section in the sidebar.
    #[serde(default)]
    pub playbooks: Option<bool>,
}

pub const POLL_CHOICES: [u64; 4] = [3, 5, 10, 30];
pub const DEFAULT_POLL: u64 = 5;

impl Settings {
    /// CSS that overrides the accent, or nothing for the default.
    /// Every selector the theme sets `--accent` with, at the same weight:
    /// coming later, this wins in light, dark, and dark "as the system".
    /// `:root:not([data-theme="light"])` is the system-dark rule's selector;
    /// without it a plain `:root` (lighter) loses there.
    pub fn accent_css(&self) -> String {
        match self.accent.as_deref().and_then(parse_color) {
            Some(color) => format!(
                ":root, :root[data-theme], :root:not([data-theme=\"light\"]) {{ --accent: {color}; --on-accent: {}; }}",
                text_on(&color)
            ),
            None => String::new(),
        }
    }

    /// Anything outside `POLL_CHOICES` (a hand-edited file) means the default.
    pub fn poll_seconds(&self) -> u64 {
        self.poll_seconds
            .filter(|s| POLL_CHOICES.contains(s))
            .unwrap_or(DEFAULT_POLL)
    }

    pub fn poll_interval(&self) -> std::time::Duration {
        std::time::Duration::from_secs(self.poll_seconds())
    }

    pub fn byte_inspector(&self) -> bool {
        self.byte_inspector.unwrap_or(true)
    }

    pub fn playbooks(&self) -> bool {
        self.playbooks.unwrap_or(true)
    }

    pub fn language_animation(&self) -> bool {
        self.language_animation.unwrap_or(true)
    }

    pub fn language(&self) -> Language {
        self.language.unwrap_or_else(Language::system)
    }
}
