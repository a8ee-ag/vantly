//! The overview: how many servers answer and what needs a look. Built from
//! what the monitors already collect; it opens no connections of its own.

use crate::{
    metrics::{ServerMetrics, Status, format::Level},
    servers::Server,
};
use std::collections::HashMap;
use vantly_i18n::{Message, Text};

/// Critical first: that is the order on screen.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Severity {
    Critical,
    Warning,
}

impl Severity {
    pub fn class(self) -> &'static str {
        match self {
            Self::Critical => "crit",
            Self::Warning => "warn",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Issue {
    pub server_id: String,
    pub server: String,
    pub severity: Severity,
    pub text: Message,
    /// Watching stopped; only the user's "Retry" starts it again.
    pub retry: bool,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Counts {
    pub total: usize,
    pub online: usize,
    /// Watched but not answering. Servers without a key are in neither.
    pub offline: usize,
}

pub fn counts(servers: &[Server], board: &HashMap<String, ServerMetrics>) -> Counts {
    let mut counts = Counts {
        total: servers.len(),
        ..Counts::default()
    };
    for metrics in servers.iter().filter_map(|s| board.get(&s.id)) {
        match metrics.status {
            Status::Live => counts.online += 1,
            Status::Connecting => {}
            _ => counts.offline += 1,
        }
    }
    counts
}

/// Problems in list order, critical ones first. `has_key` tells whether a key
/// id is still in the library.
pub fn issues(
    servers: &[Server],
    board: &HashMap<String, ServerMetrics>,
    has_key: impl Fn(&str) -> bool,
) -> Vec<Issue> {
    let mut issues = Vec::new();
    for server in servers {
        let mut add = |severity: Severity, text: Message| {
            issues.push(Issue {
                server_id: server.id.clone(),
                server: server.name.clone(),
                severity,
                text,
                retry: false,
            })
        };
        match &server.key_id {
            None => {
                add(Severity::Warning, Text::IssueNoKey.into());
                continue;
            }
            Some(id) if !has_key(id) => {
                add(Severity::Warning, Text::IssueKeyDeleted.into());
                continue;
            }
            Some(_) => {}
        }
        let Some(metrics) = board.get(&server.id) else {
            continue;
        };
        match &metrics.status {
            Status::Connecting => continue,
            Status::Failed(message) => {
                add(
                    Severity::Critical,
                    Message::from(Text::IssueOffline).with("reason", message.clone()),
                );
                continue;
            }
            Status::Halted(message) => {
                add(
                    Severity::Critical,
                    Message::from(Text::IssueHalted).with("reason", message.clone()),
                );
                if let Some(issue) = issues.last_mut() {
                    issue.retry = true;
                }
                continue;
            }
            Status::HostChanged => {
                add(Severity::Critical, Text::IssueHostChanged.into());
                continue;
            }
            Status::HostUnknown => {
                add(Severity::Warning, Text::IssueHostUnknown.into());
                continue;
            }
            Status::Live => {}
        }
        if let Some(sample) = metrics.latest() {
            let mut usage = |label: Message, percent: f32| {
                let severity = match Level::of(percent) {
                    Level::Critical => Severity::Critical,
                    Level::Warning => Severity::Warning,
                    Level::Normal => return,
                };
                add(
                    severity,
                    Message::from(Text::IssueUsage)
                        .with("what", label)
                        .with("percent", format!("{percent:.0}%")),
                );
            };
            if let Some(cpu) = sample.cpu_percent {
                usage(Message::raw("CPU"), cpu);
            }
            usage(Text::IssueMemory.into(), sample.memory_percent());
            for disk in &sample.disks {
                usage(
                    Message::from(Text::IssueDisk).with("mount", disk.mount.as_str()),
                    disk.percent(),
                );
            }
        }
        for problem in metrics.docker.iter().flatten() {
            let severity = if problem.is_critical() {
                Severity::Critical
            } else {
                Severity::Warning
            };
            add(severity, problem.message());
        }
    }
    // Stable: within a severity the list order stays.
    issues.sort_by_key(|issue| issue.severity);
    issues
}
