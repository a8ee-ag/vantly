//! The terminal panel. The shell and the tab list live in `vantly-core`;
//! here xterm.js draws them. It ships inside the app (`assets/xterm`) and
//! works offline.

pub mod views;

pub use vantly_core::terminal::*;

const XTERM_JS: &str = include_str!("../../assets/xterm/xterm.js");
const FIT_JS: &str = include_str!("../../assets/xterm/addon-fit.js");
const XTERM_CSS: &str = include_str!("../../assets/xterm/xterm.css");

/// xterm.js for the page head: loaded once, before any terminal opens.
pub fn head() -> String {
    format!("<style>{XTERM_CSS}</style><script>{XTERM_JS}</script><script>{FIT_JS}</script>")
}

#[cfg(test)]
#[path = "tests/views.rs"]
mod tests;
