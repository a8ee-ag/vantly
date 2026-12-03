//! Whether playbooks can run on this computer: Ansible is installed, starts,
//! and has the plugin that reports a run's progress.

use super::{
    docs::{ansible_doc, run},
    find_ansible,
};
use serde_json::Value;
use std::path::Path;
use vantly_i18n::{Message, Text};

/// The callback every run prints its progress with (see `process::command`).
/// It comes with the full Ansible package, not with `ansible-core` alone.
pub(super) const CALLBACK: &str = "ansible.posix.jsonl";

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Readiness {
    Ready,
    /// No `ansible-playbook` on this computer.
    Missing,
    /// Installed without `ansible.posix`.
    Incomplete,
    /// Installed, but does not start or answer; says why.
    Broken(Message),
}

impl Readiness {
    pub fn is_ready(&self) -> bool {
        *self == Self::Ready
    }
}

/// Starts Ansible once, so not for the UI thread.
pub fn readiness() -> Readiness {
    match find_ansible() {
        Some(ansible) => readiness_of(&ansible),
        None => Readiness::Missing,
    }
}

pub(super) fn readiness_of(ansible: &Path) -> Readiness {
    match run(&ansible_doc(ansible), &["-t", "callback", "-j", CALLBACK]) {
        Ok(answer) => read_answer(&answer),
        Err(reason) => Readiness::Broken(reason),
    }
}

/// `ansible-doc -j` answers `{}` for a plugin it does not have.
pub(super) fn read_answer(answer: &str) -> Readiness {
    match serde_json::from_str::<Value>(answer) {
        Ok(Value::Object(found)) if found.contains_key(CALLBACK) => Readiness::Ready,
        Ok(Value::Object(_)) => Readiness::Incomplete,
        _ => Readiness::Broken(
            Message::from(Text::AnsibleDocFailed)
                .with("reason", Message::from(Text::AnsibleBadAnswer)),
        ),
    }
}
