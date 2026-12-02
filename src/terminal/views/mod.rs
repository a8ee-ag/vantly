//! The terminal panel at the bottom of the window: tabs, one per server, each
//! an xterm.js view talking to its `Shell` through `document::eval`.
//! Everything public is listed here; the files are private.

mod page;
mod panel;
mod protocol;
mod view;

use super::Tabs;
use dioxus::prelude::*;

pub use page::DISPOSE_ALL;
pub use panel::TerminalPanel;
#[cfg(test)]
pub(super) use protocol::{BATCH, FromPage, batch, link_target};

/// The open terminals; provided by the root, used by every screen.
pub type Terminals = Signal<Tabs>;
