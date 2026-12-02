//! Step 1 of a run: Vantly signs in to every server itself, in parallel.
//! The pin is checked as for any connection, and the host key it matched is
//! what `known_hosts` will hold, so Ansible meets exactly the same hosts.

use super::{
    Job, RunEvent,
    inventory::{Target, aliases},
};
use crate::{
    servers::Server,
    ssh::{self, Connection, SshError},
};
use tokio::sync::mpsc;
use vantly_i18n::{Message, Text};
use vantly_secrets::KeySigner;

fn describe(error: SshError) -> Message {
    match error {
        SshError::HostUnknown { .. } => Text::HostKeyNotConfirmed.into(),
        other => other.into(),
    }
}

/// Step 1: signs in to every server, in parallel, keeping the host key.
pub(super) fn check_hosts(
    job: &Job,
    events: &mpsc::Sender<RunEvent>,
) -> Result<Vec<(Target, KeySigner)>, Message> {
    let servers: Vec<Server> = job.targets.iter().map(|(s, _)| s.clone()).collect();
    let names = aliases(&servers);
    let runtime = ssh::runtime().map_err(|e| Message::from(&e))?;
    let checked = runtime.block_on(async {
        let mut set = tokio::task::JoinSet::new();
        for (index, (server, signer)) in job.targets.iter().enumerate() {
            let (server, signer) = (server.clone(), signer.clone());
            set.spawn(async move {
                let result = match Connection::open(&server, signer).await {
                    Ok(connection) => {
                        let key = connection.host_key();
                        connection.close().await;
                        key.ok_or(Message::from(Text::SshHandshake))
                    }
                    Err(error) => Err(describe(error)),
                };
                (index, result)
            });
        }
        let mut results = Vec::new();
        while let Some(Ok(done)) = set.join_next().await {
            results.push(done);
        }
        results.sort_by_key(|(index, _)| *index);
        results
    });
    let mut targets = Vec::new();
    let mut failed = false;
    for (index, result) in checked {
        let (server, signer) = &job.targets[index];
        let alias = names[index].clone();
        let problem = result.as_ref().err().cloned();
        failed |= problem.is_some();
        let _ = events.blocking_send(RunEvent::HostChecked {
            server_id: server.id.clone(),
            alias: alias.clone(),
            problem,
        });
        if let Ok(host_key) = result {
            let user_key = signer.public_key().to_openssh().unwrap_or_default();
            let user_key = user_key
                .split_whitespace()
                .take(2)
                .collect::<Vec<_>>()
                .join(" ");
            targets.push((
                Target {
                    alias,
                    server: server.clone(),
                    user_key,
                    host_key,
                },
                signer.clone(),
            ));
        }
    }
    if failed || targets.len() != job.targets.len() {
        return Err(Text::AnsibleHostsFailed.into());
    }
    Ok(targets)
}
