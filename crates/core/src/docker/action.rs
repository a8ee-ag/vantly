//! Changing actions: which ones a container offers, the exact command each runs
//! and how strongly it must be confirmed. Everything here is pure and tested.

use super::{Container, Group, State};
use thiserror::Error;
use vantly_i18n::{Message, Plural, Text};

/// A typo like 40 instead of 4 should not start forty copies.
pub const MAX_REPLICAS: u32 = 50;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    Start,
    Restart,
    Stop,
    Remove,
    Scale { from: u32, to: u32 },
}

impl Action {
    pub fn label(self) -> Text {
        match self {
            Self::Start => Text::DockerStart,
            Self::Restart => Text::DockerRestart,
            Self::Stop => Text::DockerStop,
            Self::Remove => Text::DockerRemove,
            Self::Scale { .. } => Text::DockerScale,
        }
    }

    pub fn is_dangerous(self) -> bool {
        matches!(self, Self::Stop | Self::Remove)
    }
}

/// What a container row offers. An old finished Swarm copy can only be removed:
/// starting it by hand would fight Swarm.
pub fn available(container: &Container) -> Vec<Action> {
    if container.state.is_up() {
        vec![Action::Restart, Action::Stop, Action::Remove]
    } else if container.is_swarm() {
        vec![Action::Remove]
    } else {
        vec![Action::Start, Action::Remove]
    }
}

/// The scale action for a group, if its service is known and replicated.
pub fn scale_from(group: &Group) -> Option<u32> {
    group
        .service
        .as_ref()
        .filter(|s| s.scalable())
        .map(|s| s.desired)
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Request {
    pub action: Action,
    /// Container id, or the service name for `Scale`.
    pub target: String,
    /// What the user sees and types to confirm.
    pub label: String,
    pub swarm_copy: bool,
}

impl Request {
    pub fn container(action: Action, container: &Container) -> Self {
        Self {
            action,
            target: container.id.clone(),
            label: container.display_name().to_owned(),
            swarm_copy: container.is_swarm(),
        }
    }

    pub fn scale(group: &Group, from: u32, to: u32) -> Self {
        Self {
            action: Action::Scale { from, to },
            target: group.name.clone(),
            label: group.name.clone(),
            swarm_copy: false,
        }
    }

    /// The shell command. Targets are checked, not quoted: an id is hex and a
    /// service name has no shell characters, so nothing else can reach `sh`.
    pub fn command(&self) -> Result<String, ActionError> {
        if let Action::Scale { to, .. } = self.action {
            if !valid_service(&self.target) {
                return Err(ActionError::BadTarget);
            }
            if to > MAX_REPLICAS {
                return Err(ActionError::TooMany);
            }
            return Ok(format!(
                "docker service scale --detach {}={to} 2>&1",
                self.target
            ));
        }
        if !valid_id(&self.target) {
            return Err(ActionError::BadTarget);
        }
        let verb = match self.action {
            Action::Start => "start",
            Action::Restart => "restart",
            Action::Stop => "stop",
            Action::Remove => "rm -f",
            Action::Scale { .. } => unreachable!("handled above"),
        };
        Ok(format!("docker {verb} {} 2>&1", self.target))
    }
}

#[derive(Clone, Debug, Error, PartialEq, Eq)]
pub enum ActionError {
    #[error("invalid command target")]
    BadTarget,
    #[error("copies must be between 0 and {MAX_REPLICAS}")]
    TooMany,
}

impl From<&ActionError> for Message {
    fn from(error: &ActionError) -> Self {
        match error {
            ActionError::BadTarget => Text::DockerBadTarget.into(),
            ActionError::TooMany => Message::from(Text::DockerTooMany).with("max", MAX_REPLICAS),
        }
    }
}
vantly_i18n::owned_message!(ActionError);

fn valid_id(id: &str) -> bool {
    id.len() == 64 && id.chars().all(|c| c.is_ascii_hexdigit())
}

fn valid_service(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 63
        && name
            .chars()
            .next()
            .is_some_and(|c| c.is_ascii_alphanumeric())
        && name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '.'))
}

/// Parses the replica count typed in the scale dialog.
pub fn parse_replicas(text: &str) -> Result<u32, ActionError> {
    text.trim()
        .parse::<u32>()
        .ok()
        .filter(|n| *n <= MAX_REPLICAS)
        .ok_or(ActionError::TooMany)
}

/// How the dialog must look before the action may run.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Confirmation {
    /// "before → after" line, for stop and scale.
    pub change: Option<(Message, Message)>,
    /// The exact text to type; removal and every action on production.
    pub type_name: Option<String>,
    /// Swarm will bring a stopped or removed copy back.
    pub swarm_hint: bool,
}

pub fn confirmation(request: &Request, production: bool) -> Confirmation {
    let change = match request.action {
        Action::Stop => Some((State::Running.label().into(), State::Exited.label().into())),
        Action::Scale { from, to } => Some((copies(from), copies(to))),
        _ => None,
    };
    let type_name = (production || request.action == Action::Remove).then(|| request.label.clone());
    Confirmation {
        change,
        type_name,
        swarm_hint: request.swarm_copy && request.action.is_dangerous(),
    }
}

impl Confirmation {
    pub fn accepts(&self, typed: &str) -> bool {
        self.type_name
            .as_deref()
            .is_none_or(|name| typed.trim() == name)
    }
}

pub fn copies(n: u32) -> Message {
    Message::Count(n.into(), Plural::Copies)
}
