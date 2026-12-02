//! Interactive SSH shell. The shell and the tab list know nothing about the
//! screen; the app draws them with xterm.js.

mod shell;
mod stream;
mod tabs;

pub use shell::{Event, Events, Input, Shell};
pub use tabs::Tabs;

#[cfg(test)]
#[path = "tests/terminal.rs"]
mod tests;
