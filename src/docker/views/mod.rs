//! The Docker block on the server page: Swarm groups with their copies, single
//! containers, and one confirmation dialog for every changing action.
//! Everything public is listed here; the files are private.

mod confirm;
mod panel;
mod pending;
mod remote;
mod rows;

pub use panel::DockerPanel;
