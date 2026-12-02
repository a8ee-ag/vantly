//! What the server's Docker looks like: containers, Swarm services and their
//! copies. Swarm copies of one service are grouped; everything else stays a
//! single row.

use super::Problem;
use vantly_i18n::Text;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum State {
    Running,
    Restarting,
    Paused,
    Created,
    Exited,
    Dead,
    Other,
}

impl State {
    pub(super) fn parse(text: &str) -> Self {
        match text {
            "running" => Self::Running,
            "restarting" => Self::Restarting,
            "paused" => Self::Paused,
            "created" => Self::Created,
            "exited" => Self::Exited,
            "dead" => Self::Dead,
            _ => Self::Other,
        }
    }

    /// Up in some form: stopping makes sense, starting does not.
    pub fn is_up(self) -> bool {
        matches!(self, Self::Running | Self::Restarting | Self::Paused)
    }

    pub fn label(self) -> Text {
        match self {
            Self::Running => Text::StateRunning,
            Self::Restarting => Text::StateRestarting,
            Self::Paused => Text::StatePaused,
            Self::Created => Text::StateCreated,
            Self::Exited => Text::StateExited,
            Self::Dead => Text::StateDead,
            Self::Other => Text::StateOther,
        }
    }

    pub fn class(self) -> &'static str {
        match self {
            Self::Running => "live",
            Self::Restarting | Self::Paused | Self::Created => "notice",
            Self::Exited | Self::Other => "muted",
            Self::Dead => "error",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Container {
    /// Full 64-character id; commands use it, never the name.
    pub id: String,
    pub name: String,
    pub image: String,
    pub state: State,
    /// Docker's own wording, e.g. "Up 3 hours (healthy)".
    pub status: String,
    pub swarm_service: Option<String>,
    pub compose_project: Option<String>,
}

impl Container {
    pub fn is_swarm(&self) -> bool {
        self.swarm_service.is_some()
    }

    /// Swarm names copies `service.slot.taskid`; the task id only adds noise.
    pub fn display_name(&self) -> &str {
        if self.is_swarm()
            && let Some((head, task)) = self.name.rsplit_once('.')
            && task.len() == 25
            && task.chars().all(|c| c.is_ascii_alphanumeric())
        {
            return head;
        }
        &self.name
    }

    pub(super) fn slot(&self) -> Option<u32> {
        self.display_name().rsplit_once('.')?.1.parse().ok()
    }

    pub fn short_id(&self) -> &str {
        &self.id[..self.id.len().min(12)]
    }

    /// From Docker's status text: "Up 3 hours (unhealthy)",
    /// "Up 5 seconds (health: starting)". No healthcheck means `None`.
    pub fn health(&self) -> Health {
        let status = self.status.to_ascii_lowercase();
        if status.contains("(unhealthy)") {
            Health::Unhealthy
        } else if status.contains("(health: starting)") {
            Health::Starting
        } else if status.contains("(healthy)") {
            Health::Healthy
        } else {
            Health::None
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Health {
    None,
    Starting,
    Healthy,
    Unhealthy,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    Replicated,
    Global,
    /// "replicated job" / "global job": runs to completion, then 0 copies is normal.
    Job,
    Other,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Service {
    pub name: String,
    pub mode: Mode,
    pub running: u32,
    pub desired: u32,
    /// Jobs only: copies that finished, from "0/1 (1/1 completed)".
    pub completed: Option<u32>,
}

impl Service {
    /// Only replicated services have a copy count to change.
    pub fn scalable(&self) -> bool {
        self.mode == Mode::Replicated
    }

    /// Fewer copies than asked for. A job that finished has none running by
    /// design; it is short only when nothing runs and not all finished.
    pub fn is_short(&self) -> bool {
        match self.mode {
            Mode::Job => self.running == 0 && self.completed.unwrap_or(0) < self.desired,
            _ => self.running < self.desired,
        }
    }
}

/// Copies of one Swarm service. `service` is `None` on a worker node, where
/// Docker shows the copies but not the service itself.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Group {
    pub name: String,
    pub service: Option<Service>,
    /// Running copies first, then by slot; old stopped copies last.
    pub containers: Vec<Container>,
}

impl Group {
    pub fn current(&self) -> Vec<&Container> {
        self.containers.iter().filter(|c| c.state.is_up()).collect()
    }

    /// Swarm keeps a few finished copies as history.
    pub fn finished(&self) -> Vec<&Container> {
        self.containers
            .iter()
            .filter(|c| !c.state.is_up())
            .collect()
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Snapshot {
    pub groups: Vec<Group>,
    /// Compose and hand-started containers, by name.
    pub single: Vec<Container>,
}

impl Snapshot {
    pub fn is_empty(&self) -> bool {
        self.groups.is_empty() && self.single.is_empty()
    }

    /// Only what differs from what was asked for. Stopped containers are not
    /// problems: Docker cannot tell a crash from a deliberate stop.
    pub fn problems(&self) -> Vec<Problem> {
        let mut problems = Vec::new();
        for group in &self.groups {
            if let Some(service) = &group.service
                && service.is_short()
            {
                problems.push(Problem::Replicas {
                    service: service.name.clone(),
                    running: service.running,
                    desired: service.desired,
                });
            }
        }
        let running = self
            .groups
            .iter()
            .flat_map(|group| group.current())
            .chain(self.single.iter().filter(|c| c.state.is_up()));
        for container in running {
            let name = container.display_name().to_owned();
            if container.state == State::Restarting {
                problems.push(Problem::Restarting(name));
            } else if container.health() == Health::Unhealthy {
                problems.push(Problem::Unhealthy(name));
            }
        }
        problems
    }
}
