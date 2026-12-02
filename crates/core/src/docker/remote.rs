//! Docker over SSH: one short connection per list or action, nothing kept open.

use super::{ActionError, ListError, Request, Snapshot, list_command, parse};
use crate::{
    servers::Server,
    ssh::{Connection, SshError},
};
use std::time::Duration;
use thiserror::Error;
use vantly_i18n::{Message, Text};
use vantly_secrets::KeySigner;

#[derive(Clone, Debug, Error, PartialEq, Eq)]
pub enum DockerError {
    #[error(transparent)]
    Ssh(#[from] SshError),
    #[error(transparent)]
    List(#[from] ListError),
    #[error(transparent)]
    Rejected(#[from] ActionError),
    /// Docker's own text, `None` when it printed nothing.
    #[error("docker returned an error: {0:?}")]
    Command(Option<String>),
    /// Our wait ended, the action did not: the daemon keeps going.
    #[error("docker is still working after {0} s")]
    StillRunning(u64),
}

/// How long an action may take: `docker stop` waits for the container's
/// grace period (10 s by default, often 30 s to 2 minutes for databases)
/// before it returns.
const ACTION_TIMEOUT: Duration = Duration::from_secs(180);

impl From<&DockerError> for Message {
    fn from(error: &DockerError) -> Self {
        match error {
            DockerError::Ssh(error) => error.into(),
            DockerError::List(error) => error.into(),
            DockerError::Rejected(error) => error.into(),
            DockerError::Command(Some(reason)) => {
                Message::from(Text::DockerCommand).with("reason", reason.as_str())
            }
            DockerError::Command(None) => Text::DockerCommandSilent.into(),
            DockerError::StillRunning(secs) => {
                Message::from(Text::DockerStillRunning).with("secs", *secs)
            }
        }
    }
}
vantly_i18n::owned_message!(DockerError);

pub async fn fetch(server: &Server, key: KeySigner) -> Result<Snapshot, DockerError> {
    let connection = Connection::open(server, key).await?;
    let output = connection.run(&list_command()).await;
    connection.close().await;
    Ok(parse(&String::from_utf8_lossy(&output?.stdout))?)
}

/// Runs one action; the command is built (and checked) before connecting.
pub async fn apply(server: &Server, key: KeySigner, request: &Request) -> Result<(), DockerError> {
    apply_within(server, key, request, ACTION_TIMEOUT).await
}

pub(crate) async fn apply_within(
    server: &Server,
    key: KeySigner,
    request: &Request,
    limit: Duration,
) -> Result<(), DockerError> {
    let command = request.command()?;
    let connection = Connection::open(server, key).await?;
    let output = connection.run_within(&command, limit).await;
    connection.close().await;
    let output = match output {
        // The request reached the daemon; only our wait is over.
        Err(SshError::Timeout(secs)) => return Err(DockerError::StillRunning(secs)),
        other => other?,
    };
    match output.status {
        Some(0) => Ok(()),
        _ => {
            let text = output.text();
            let last = text.lines().rfind(|l| !l.trim().is_empty());
            Err(DockerError::Command(
                last.map(|line| line.chars().take(300).collect()),
            ))
        }
    }
}
