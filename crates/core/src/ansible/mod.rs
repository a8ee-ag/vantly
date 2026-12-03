//! Running Ansible playbooks from this Mac on chosen servers. Nothing is
//! installed on the servers; keys reach `ansible-playbook` only through a
//! private ssh-agent, and host keys must be exactly the pinned ones.
//! Everything public is listed here; the files are private.

mod diff;
mod docs;
mod events;
mod header;
mod hosts;
mod inventory;
pub mod own;
mod process;
mod ready;
mod run;
mod select;
mod syntax;

pub use diff::{Change, line_diff};
pub use docs::{
    ModuleSummary, PLAY_KEYWORDS, Parameter, TASK_KEYWORDS, modules, parameters, parse_modules,
    parse_parameters, plain, valid_module,
};
pub use events::{Diff, Event, HostResult, Recap, Status, parse_line};
pub use header::{MASK, SecretAsk, mask, secret_asks, valid_var};
pub use inventory::{Target, aliases, inventory, known_hosts, ssh_config};
pub use process::{Ansible, find_ansible};
pub use ready::{Readiness, readiness};
pub use run::{Job, Run, RunEvent, RunEvents};
pub use select::{host_patterns, preselect};
pub use syntax::{error_line, syntax_check};

#[cfg(test)]
#[path = "tests/ansible.rs"]
mod tests;
