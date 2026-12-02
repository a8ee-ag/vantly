//! Server screens: the list, its rows, the add/edit form and the connection
//! check. Everything public is listed here; the files are private.

mod drag;
mod form;
mod list;
mod page;
mod probe;
mod row;

use crate::servers::Server;
use dioxus::prelude::*;

pub use list::ServerList;

/// The server page on screen, if any. Shared so the overview can open one.
#[derive(Clone, Copy)]
pub struct OpenServer(pub Signal<Option<String>>);

/// Case-insensitive match on the name; addresses are not searched, the list
/// does not show them.
pub fn matches_search(server: &Server, query: &str) -> bool {
    let query = query.trim().to_lowercase();
    query.is_empty() || server.name.to_lowercase().contains(&query)
}
