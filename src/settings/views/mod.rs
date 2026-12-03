//! The settings section, and the scripts that apply the theme to the page.
//! Everything public is listed here; the files are private.

mod ansible;
mod appearance;
mod change;
mod lock;
mod monitoring;
mod page;
mod playbooks;
mod theme;

pub use change::change;
pub use page::SettingsPage;
pub use theme::{TOGGLE_THEME_SCRIPT, apply_theme, theme_from_code, theme_head};
