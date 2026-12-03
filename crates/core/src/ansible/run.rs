//! One run of a playbook on chosen servers, on its own thread:
//!
//! 1. Vantly signs in to every server itself: the pin is checked and the
//!    host key it matched is kept. A server that fails stops the run.
//! 2. A private folder gets the playbook, the inventory, an ssh config and a
//!    `known_hosts` with exactly those keys, and the secrets (vars file).
//! 3. A private ssh-agent signs with Vantly's keys for this run only.
//! 4. `ansible-playbook` runs; its JSON events and its error lines come
//!    back with every secret masked. Stopping kills it and its ssh.
//!
//! When the run ends the agent stops and the folder is deleted.

use super::{
    Event,
    events::{Line, read_line},
    header::Masker,
    hosts::check_hosts,
    inventory::{Target, inventory, key_file, known_hosts, ssh_config},
    process::{Ansible, Tool, WorkDir, command, tidy},
};
use crate::servers::Server;
use std::{
    io::{BufRead, BufReader},
    process::Stdio,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
    },
};
use tokio::sync::mpsc;
use vantly_i18n::{Message, Text};
use vantly_secrets::{Agent, KeySigner};
use zeroize::Zeroizing;

/// Events waiting for the screen; past this the readers wait.
const QUEUE: usize = 256;

pub struct Job {
    pub ansible: Ansible,
    pub playbook: String,
    pub targets: Vec<(Server, KeySigner)>,
    /// `--check --diff`: nothing changes on the servers.
    pub check: bool,
    /// Declared secrets with their values, for the vars file and masking.
    pub secrets: Vec<(String, Zeroizing<String>)>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum RunEvent {
    /// Step 1 for one server: `problem` is `None` when it passed.
    HostChecked {
        server_id: String,
        alias: String,
        problem: Option<Message>,
    },
    Started,
    Ansible(Event),
    /// A line that is not an event (warnings, errors), secrets masked.
    Log(String),
    /// The exit code of `ansible-playbook` (0 all good, 2 failures, 4
    /// unreachable), or why the run did not happen.
    Finished(Result<i32, Message>),
}

pub type RunEvents = mpsc::Receiver<RunEvent>;

pub struct Run {
    stopped: Arc<AtomicBool>,
    pid: Arc<Mutex<Option<u32>>>,
}

impl Run {
    pub fn start(job: Job) -> (Self, RunEvents) {
        let (events, receiver) = mpsc::channel(QUEUE);
        let run = Self {
            stopped: Arc::default(),
            pid: Arc::default(),
        };
        let (stopped, pid, fallback) = (run.stopped.clone(), run.pid.clone(), events.clone());
        let started = std::thread::Builder::new()
            .name("ansible-run".into())
            .spawn(move || {
                let result = execute(job, &events, &stopped, &pid);
                let _ = events.blocking_send(RunEvent::Finished(result));
            });
        if let Err(error) = started {
            let message = Message::from(Text::AnsibleStartFailed).with("reason", error.to_string());
            let _ = fallback.try_send(RunEvent::Finished(Err(message)));
        }
        (run, receiver)
    }

    /// Ends `ansible-playbook` and the ssh it started (its process group).
    pub fn stop(&self) {
        self.stopped.store(true, Ordering::SeqCst);
        if let Some(pid) = *self.pid.lock().unwrap_or_else(|p| p.into_inner()) {
            let _ = std::process::Command::new("/bin/kill")
                .args(["-TERM", &format!("-{pid}")])
                .status();
        }
    }
}

impl Drop for Run {
    fn drop(&mut self) {
        self.stop();
    }
}

fn execute(
    job: Job,
    events: &mpsc::Sender<RunEvent>,
    stopped: &AtomicBool,
    pid: &Mutex<Option<u32>>,
) -> Result<i32, Message> {
    if job.targets.is_empty() {
        return Err(Text::AnsibleNoTargets.into());
    }
    let targets = check_hosts(&job, events)?;
    if stopped.load(Ordering::SeqCst) {
        return Err(Text::AnsibleStopped.into());
    }
    let failed = |reason: String| Message::from(Text::AnsibleStartFailed).with("reason", reason);
    let dir = WorkDir::new().map_err(|e| failed(e.to_string()))?;
    let sockets = WorkDir::short().map_err(|e| failed(e.to_string()))?;
    let list: Vec<Target> = targets.iter().map(|(t, _)| t.clone()).collect();
    let mut files: Vec<(String, Vec<u8>)> = vec![
        ("playbook.yml".into(), job.playbook.clone().into_bytes()),
        ("inventory.ini".into(), inventory(&list).into_bytes()),
        (
            "ssh_config".into(),
            ssh_config(&list, dir.path()).into_bytes(),
        ),
        ("known_hosts".into(), known_hosts(&list).into_bytes()),
        ("ansible.cfg".into(), Vec::new()),
    ];
    for target in &list {
        files.push((
            format!("keys/{}", key_file(target)),
            target.user_key.clone().into_bytes(),
        ));
    }
    for (name, bytes) in &files {
        dir.write(name, bytes).map_err(|e| failed(e.to_string()))?;
    }
    let vars: serde_json::Map<String, serde_json::Value> = job
        .secrets
        .iter()
        .map(|(name, value)| (name.clone(), serde_json::Value::String(value.to_string())))
        .collect();
    let vars = Zeroizing::new(serde_json::to_vec(&vars).unwrap_or_default());
    dir.write("vars.json", &vars)
        .map_err(|e| failed(e.to_string()))?;
    drop(vars);

    let agent = Agent::start(targets.into_iter().map(|(_, signer)| signer).collect())
        .map_err(|e| Message::from(&e))?;
    let mut ansible = command(&job.ansible, Tool::Playbook, dir.path(), sockets.path());
    ansible
        .args(["-i", "inventory.ini", "-e", "@vars.json", "playbook.yml"])
        .env("SSH_AUTH_SOCK", agent.socket())
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    if job.check {
        ansible.args(["--check", "--diff"]);
    }
    #[cfg(unix)]
    std::os::unix::process::CommandExt::process_group(&mut ansible, 0);
    let mut child = ansible.spawn().map_err(|e| failed(e.to_string()))?;
    *pid.lock().unwrap_or_else(|p| p.into_inner()) = Some(child.id());
    let _ = events.blocking_send(RunEvent::Started);

    let values: Vec<&str> = job.secrets.iter().map(|(_, v)| v.as_str()).collect();
    let hide = Masker::new(&values);
    let stderr = child.stderr.take();
    std::thread::scope(|scope| {
        if let Some(stderr) = stderr {
            let (hide, events, dir) = (&hide, events.clone(), dir.path());
            scope.spawn(move || {
                for line in BufReader::new(stderr).lines().map_while(Result::ok) {
                    if !line.trim().is_empty() {
                        let _ = events.blocking_send(RunEvent::Log(tidy(&hide.text(&line), dir)));
                    }
                }
            });
        }
        if let Some(stdout) = child.stdout.take() {
            for line in BufReader::new(stdout).lines().map_while(Result::ok) {
                if line.trim().is_empty() {
                    continue;
                }
                let event = match read_line(&line, &hide) {
                    Line::Event(event) => RunEvent::Ansible(event),
                    Line::Other(text) => RunEvent::Log(tidy(&text, dir.path())),
                };
                let _ = events.blocking_send(event);
            }
        }
    });
    let status = child.wait().map_err(|e| failed(e.to_string()))?;
    *pid.lock().unwrap_or_else(|p| p.into_inner()) = None;
    drop(agent);
    if stopped.load(Ordering::SeqCst) {
        return Err(Text::AnsibleStopped.into());
    }
    Ok(status.code().unwrap_or(-1))
}
