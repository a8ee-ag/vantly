//! What the screens know about one server: its connection status and history.

use super::{History, Sample, Update, monitor};
use std::time::Duration;

/// How far back the charts go.
pub const HISTORY: Duration = Duration::from_secs(600);

/// Samples that cover `HISTORY` at the given polling interval.
pub fn history_len(interval: Duration) -> usize {
    (HISTORY.as_secs() / interval.as_secs().max(1)).max(2) as usize
}

#[derive(Clone, Debug, PartialEq)]
pub enum Status {
    Connecting,
    Live,
    HostUnknown,
    HostChanged,
    Failed(vantly_i18n::Message),
    /// Not retried until the user asks (`Fleet::retry`).
    Halted(vantly_i18n::Message),
}

/// Everything the screens know about one server.
#[derive(Clone, Debug, PartialEq)]
pub struct ServerMetrics {
    pub status: Status,
    pub system: Option<String>,
    pub history: History,
    /// `None` until the first Docker list; kept across reconnects.
    pub docker: Option<Vec<crate::docker::Problem>>,
}

impl Default for ServerMetrics {
    fn default() -> Self {
        Self::new(monitor::DEFAULT_INTERVAL)
    }
}

impl ServerMetrics {
    pub fn new(interval: Duration) -> Self {
        Self {
            status: Status::Connecting,
            system: None,
            history: History::new(history_len(interval)),
            docker: None,
        }
    }

    /// Past samples stay on failure: the last known state is still useful.
    pub fn apply(&mut self, update: Update) {
        match update {
            // A retry after a failure keeps the failure on screen until it
            // succeeds, so offline servers do not blink every 30 seconds.
            Update::Connecting if matches!(self.status, Status::Failed(_)) => {}
            Update::Connecting => self.status = Status::Connecting,
            Update::Online { system } => {
                self.status = Status::Live;
                self.system = Some(system).filter(|s| !s.is_empty());
            }
            Update::Sample(sample) => {
                self.status = Status::Live;
                self.history.push(sample);
            }
            Update::Docker(problems) => self.docker = Some(problems),
            Update::HostKey(crate::ssh::SshError::HostChanged { .. }) => {
                self.status = Status::HostChanged
            }
            Update::HostKey(_) => self.status = Status::HostUnknown,
            Update::Failed(message) => self.status = Status::Failed(message),
            Update::Halted(message) => self.status = Status::Halted(message),
        }
    }

    pub fn latest(&self) -> Option<&Sample> {
        self.history.latest()
    }
}
