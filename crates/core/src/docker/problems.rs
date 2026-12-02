//! Docker signals for "Needs attention": only what differs from what was asked for.

use super::{ListError, Snapshot};
use vantly_i18n::{Message, Text};

/// A Docker signal for the overview.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Problem {
    /// The container's own healthcheck fails.
    Unhealthy(String),
    /// Docker keeps restarting it.
    Restarting(String),
    /// A Swarm service runs fewer copies than it should.
    Replicas {
        service: String,
        running: u32,
        desired: u32,
    },
    /// Docker is installed but does not answer.
    Unavailable(Message),
}

impl Problem {
    pub fn is_critical(&self) -> bool {
        match self {
            Self::Unhealthy(_) | Self::Restarting(_) => true,
            Self::Replicas { running, .. } => *running == 0,
            Self::Unavailable(_) => false,
        }
    }

    pub fn message(&self) -> Message {
        match self {
            Self::Unhealthy(name) => {
                Message::from(Text::ProblemUnhealthy).with("name", name.as_str())
            }
            Self::Restarting(name) => {
                Message::from(Text::ProblemRestarting).with("name", name.as_str())
            }
            Self::Replicas {
                service,
                running,
                desired,
            } => Message::from(Text::ProblemReplicas)
                .with("service", service.as_str())
                .with("running", *running)
                .with("desired", *desired),
            Self::Unavailable(reason) => {
                Message::from(Text::ProblemUnavailable).with("reason", reason.clone())
            }
        }
    }
}

/// A server without Docker, or without access to it, has nothing to report.
pub fn problems_from(result: Result<Snapshot, ListError>) -> Vec<Problem> {
    match result {
        Ok(snapshot) => snapshot.problems(),
        Err(ListError::Failed(message)) => vec![Problem::Unavailable(message.into())],
        Err(error @ ListError::NoAnswer(_)) => vec![Problem::Unavailable(Message::from(&error))],
        Err(ListError::NotInstalled | ListError::Denied | ListError::Malformed(_)) => Vec::new(),
    }
}
