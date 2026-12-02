//! The one read-only command that lists containers and services, and its
//! parser. Labels come from whoever runs a container, so nothing they hold
//! may change how the output is read.

use super::{Container, Group, Mode, Service, Snapshot, State};
use std::collections::BTreeMap;
use thiserror::Error;
use vantly_i18n::{Message, Text};

/// Seconds each docker command may take on the server; all three together
/// stay under the SSH command limit (20 s).
const LIMIT: u32 = 6;

/// One JSON object per container. Every field goes through Go's `json`, so a
/// label can't add a line, a tab or a fake `@@` section: labels come from
/// whoever starts the container or built its image.
const PS_FORMAT: &str = concat!(
    r#"{"id":{{json .ID}},"name":{{json .Names}},"image":{{json .Image}},"#,
    r#""state":{{json .State}},"status":{{json .Status}},"#,
    r#""service":{{json (.Label "com.docker.swarm.service.name")}},"#,
    r#""project":{{json (.Label "com.docker.compose.project")}}}"#,
);
const SERVICES_FORMAT: &str =
    r#"{"name":{{json .Name}},"mode":{{json .Mode}},"replicas":{{json .Replicas}}}"#;

/// POSIX sh. `@@status` carries the exit code of `docker ps`: on failure its
/// section holds the error text instead of rows. A non-manager node prints no
/// services. `@@swarm` is this node's Swarm state: a Swarm label on a
/// container is believed only on a Swarm node.
///
/// `timeout` ends a hung docker CLI on the server itself (stuck dockerd or
/// containerd): closing our channel alone may leave the process behind.
pub fn list_command() -> String {
    format!(
        "export LC_ALL=C; \
echo @@ps; timeout {LIMIT} docker ps -a --no-trunc --format '{PS_FORMAT}' 2>&1; echo \"@@status $?\"; \
echo @@services; timeout {LIMIT} docker service ls --format '{SERVICES_FORMAT}' 2>/dev/null; \
echo @@swarm; timeout {LIMIT} docker info --format '{{{{json .Swarm.LocalNodeState}}}}' 2>/dev/null; \
true"
    )
}

#[derive(Clone, Debug, Error, PartialEq, Eq)]
pub enum ListError {
    #[error("docker is not installed")]
    NotInstalled,
    #[error("no access to docker")]
    Denied,
    #[error("docker failed: {0}")]
    Failed(String),
    /// `timeout` stopped the docker CLI: dockerd or containerd is stuck.
    #[error("docker did not answer in {0} s")]
    NoAnswer(u32),
    #[error("unexpected docker output ({0})")]
    Malformed(&'static str),
}

impl From<&ListError> for Message {
    fn from(error: &ListError) -> Self {
        match error {
            ListError::NotInstalled => Text::DockerNotInstalled.into(),
            ListError::Denied => Text::DockerDenied.into(),
            ListError::Failed(reason) => {
                Message::from(Text::DockerFailed).with("reason", reason.as_str())
            }
            ListError::NoAnswer(seconds) => {
                Message::from(Text::DockerNoAnswer).with("seconds", *seconds)
            }
            ListError::Malformed(part) => Message::from(Text::DockerMalformed).with("part", *part),
        }
    }
}

fn section<'a>(output: &'a str, name: &str) -> Option<&'a str> {
    let marker = format!("@@{name}\n");
    let start = output.find(&marker)? + marker.len();
    let rest = &output[start..];
    // An empty section is followed directly by the next marker.
    let end = if rest.starts_with("@@") {
        0
    } else {
        rest.find("\n@@").map(|i| i + 1).unwrap_or(rest.len())
    };
    Some(&rest[..end])
}

fn exit_status(output: &str) -> Option<i32> {
    output
        .lines()
        .find_map(|line| line.strip_prefix("@@status "))
        .and_then(|code| code.trim().parse().ok())
}

fn optional(text: &str) -> Option<String> {
    let text = text.trim();
    (!text.is_empty() && text != "<no value>").then(|| text.to_owned())
}

#[derive(serde::Deserialize)]
struct ContainerRow {
    id: String,
    name: String,
    image: String,
    state: String,
    status: String,
    service: String,
    project: String,
}

#[derive(serde::Deserialize)]
struct ServiceRow {
    name: String,
    mode: String,
    replicas: String,
}

fn parse_container(line: &str) -> Option<Container> {
    let row: ContainerRow = serde_json::from_str(line).ok()?;
    let id = row.id.trim();
    if id.len() != 64 || !id.chars().all(|c| c.is_ascii_hexdigit()) {
        return None;
    }
    Some(Container {
        id: id.to_ascii_lowercase(),
        name: row.name.trim().to_owned(),
        image: row.image.trim().to_owned(),
        state: State::parse(row.state.trim()),
        status: row.status.trim().to_owned(),
        swarm_service: optional(&row.service),
        compose_project: optional(&row.project),
    })
}

fn count_pair(text: &str) -> Option<(u32, u32)> {
    let (left, right) = text.split_once('/')?;
    Some((left.parse().ok()?, right.parse().ok()?))
}

/// "4/4", "3/4 (max 1 per node)", jobs: "0/1 (1/1 completed)".
/// Returns running, desired and, for jobs, how many completed.
fn parse_replicas(text: &str) -> Option<(u32, u32, Option<u32>)> {
    let mut words = text.split_whitespace();
    let (running, desired) = count_pair(words.next()?)?;
    let completed = text
        .split_once('(')
        .and_then(|(_, rest)| rest.strip_suffix("completed)"))
        .and_then(|inner| count_pair(inner.trim()))
        .map(|(done, _)| done);
    Some((running, desired, completed))
}

fn parse_service(line: &str) -> Option<Service> {
    let row: ServiceRow = serde_json::from_str(line).ok()?;
    let name = row.name.trim();
    let mode = match row.mode.trim() {
        "replicated" => Mode::Replicated,
        "global" => Mode::Global,
        "replicated job" | "global job" => Mode::Job,
        _ => Mode::Other,
    };
    let (running, desired, completed) = parse_replicas(&row.replicas)?;
    (!name.is_empty()).then(|| Service {
        name: name.to_owned(),
        mode,
        running,
        desired,
        completed,
    })
}

/// Rows are JSON objects; anything else on stdout or stderr is Docker
/// talking (e.g. "WARNING: Error loading config file") and is skipped.
fn rows(section: &str) -> impl Iterator<Item = &str> {
    section
        .lines()
        .map(str::trim)
        .filter(|line| line.starts_with('{'))
}

/// Docker's own words for a user outside the `docker` group, old and new:
/// "permission denied while trying to connect to the Docker daemon socket
/// at unix:///var/run/docker.sock" / "… to the docker API at unix://…".
/// Any other "permission denied" (a config file, a volume) is a plain failure
/// and must show its text.
fn socket_denied(lower: &str) -> bool {
    lower.lines().any(|line| {
        line.contains("permission denied while trying to connect to the docker")
            || (line.contains("permission denied") && line.contains("docker.sock"))
    })
}

fn classify_failure(code: i32, text: &str) -> ListError {
    let lower = text.to_ascii_lowercase();
    // GNU and busybox `timeout` exit with 124 when they stop the command.
    if code == 124 {
        ListError::NoAnswer(LIMIT)
    } else if code == 127
        || lower.contains("docker: not found")
        || lower.contains("command not found")
    {
        ListError::NotInstalled
    } else if socket_denied(&lower) {
        ListError::Denied
    } else {
        let first = text.lines().find(|l| !l.trim().is_empty()).unwrap_or("");
        ListError::Failed(first.trim().chars().take(300).collect())
    }
}

pub fn parse(output: &str) -> Result<Snapshot, ListError> {
    let ps = section(output, "ps").ok_or(ListError::Malformed("no container list"))?;
    let code = exit_status(output).ok_or(ListError::Malformed("no exit status"))?;
    // `section` stops at the next "@@", so the status line is not in `ps`.
    if code != 0 {
        return Err(classify_failure(code, ps));
    }
    let mut containers = Vec::new();
    for line in rows(ps) {
        containers.push(parse_container(line).ok_or(ListError::Malformed("container row"))?);
    }
    let services: Vec<Service> = rows(section(output, "services").unwrap_or(""))
        .filter_map(parse_service)
        .collect();
    let swarm_node = section(output, "swarm")
        .and_then(|text| serde_json::from_str::<String>(text.trim()).ok())
        .is_some_and(|state| state == "active");
    trust_swarm_labels(&mut containers, &services, swarm_node);
    Ok(assemble(containers, services))
}

/// A Swarm label is only a label: anyone who runs a container can set it.
/// Off Swarm it means nothing; on a manager the service must exist. A worker
/// can't list services, so there the label is the only hint there is.
fn trust_swarm_labels(containers: &mut [Container], services: &[Service], swarm_node: bool) {
    for container in containers {
        let known = match &container.swarm_service {
            None => continue,
            Some(_) if !swarm_node => false,
            Some(_) if services.is_empty() => true,
            Some(name) => services.iter().any(|s| &s.name == name),
        };
        if !known {
            container.swarm_service = None;
        }
    }
}

fn assemble(containers: Vec<Container>, services: Vec<Service>) -> Snapshot {
    let mut groups: BTreeMap<String, Group> = services
        .into_iter()
        .map(|service| {
            let group = Group {
                name: service.name.clone(),
                service: Some(service),
                containers: Vec::new(),
            };
            (group.name.clone(), group)
        })
        .collect();
    let mut single = Vec::new();
    for container in containers {
        match container.swarm_service.clone() {
            Some(name) => groups
                .entry(name.clone())
                .or_insert_with(|| Group {
                    name,
                    service: None,
                    containers: Vec::new(),
                })
                .containers
                .push(container),
            None => single.push(container),
        }
    }
    for group in groups.values_mut() {
        group.containers.sort_by(|a, b| {
            (!a.state.is_up(), a.slot().unwrap_or(u32::MAX), &a.name).cmp(&(
                !b.state.is_up(),
                b.slot().unwrap_or(u32::MAX),
                &b.name,
            ))
        });
    }
    single.sort_by(|a, b| a.name.cmp(&b.name));
    Snapshot {
        groups: groups.into_values().collect(),
        single,
    }
}
