//! Port forwarding over SSH: saved rules (local `-L`, remote `-R`, SOCKS `-D`),
//! one SSH connection per server for all its running rules.
//! Everything listens on loopback only.

mod model;
mod socks;
mod tunnel;

pub use model::{Kind, KindChoice, Rule, RuleDraft, RuleError, check_rules, rules_file};
pub use tunnel::{Report, RuleState, Tunnel};

#[cfg(test)]
#[path = "tests/forwarding.rs"]
mod tests;
