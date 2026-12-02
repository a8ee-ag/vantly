//! Docker without an agent: the `docker` CLI over SSH. One read-only command
//! lists everything; actions are built only from checked ids and names.

mod action;
mod containers;
mod list;
mod problems;
mod remote;

pub use action::{
    Action, ActionError, Confirmation, MAX_REPLICAS, Request, available, confirmation, copies,
    parse_replicas, scale_from,
};
pub use containers::{Container, Group, Health, Mode, Service, Snapshot, State};
pub use list::{ListError, list_command, parse};
pub use problems::{Problem, problems_from};
#[cfg(test)]
pub(crate) use remote::apply_within;
pub use remote::{DockerError, apply, fetch};

#[cfg(test)]
#[path = "tests/docker.rs"]
mod tests;
