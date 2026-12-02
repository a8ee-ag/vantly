//! App settings kept in `settings.json`, the one plain file: language, theme,
//! accent, overview picture, metrics interval, terminal panel and lock screen.
//! Nothing secret goes here.

mod accent;
mod choices;
mod file;
mod lock;
mod model;
mod panel;
pub mod views;

pub use crate::i18n::Language;
pub use accent::{ACCENTS, parse_color, text_on};
pub use choices::{ByteView, OverviewArt, RainDensity, RainSpeed, Theme};
pub use file::{load, save, settings_file};
pub use lock::{AUTOLOCK_CHOICES, DEFAULT_AUTOLOCK, LockSettings};
pub use model::{DEFAULT_POLL, POLL_CHOICES, Settings};
pub use panel::{Dock, PANEL_MAX, PANEL_MIN, TerminalLayout};

#[cfg(test)]
use file::{load_from, save_to};

#[cfg(test)]
#[path = "tests/settings.rs"]
mod tests;
