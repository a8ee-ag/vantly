//! macOS shell: the window and the root component.

mod autolock;
mod banners;
mod lock;
pub mod rain;
mod root;
pub mod symbol;
pub mod window;

pub use root::{App, Session, SettingsProblem};
