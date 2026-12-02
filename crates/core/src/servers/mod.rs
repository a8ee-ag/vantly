//! Servers added by hand: the model and the sealed list on disk.

mod model;
mod store;

pub use model::{
    EntryProblem, Server, ServerDraft, ServerError, apply_order, check_list, new_id, parse_groups,
    valid_group, valid_id,
};
pub use store::ServerStore;

#[cfg(test)]
#[path = "tests/servers.rs"]
mod tests;
