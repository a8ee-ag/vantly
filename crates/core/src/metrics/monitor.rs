//! A background watcher per server: one SSH connection, one reading every few
//! seconds and a Docker list once a minute. Dropping the `Monitor` closes the
//! connection.

use super::{
    reading::{COMMAND, ReadingError, parse},
    series::{Sample, Tracker},
};
use crate::{
    docker::{self, Problem},
    servers::Server,
    ssh::{self, Connection, SshError},
};
use std::{
    convert::Infallible,
    panic::{AssertUnwindSafe, catch_unwind},
    sync::{Arc, Mutex, PoisonError},
    time::{Duration, Instant},
};
use tokio::sync::{oneshot, watch};
use vantly_i18n::{Message, Text};
use vantly_secrets::KeySigner;

pub const DEFAULT_INTERVAL: Duration = Duration::from_secs(5);
pub const RETRY: Duration = Duration::from_secs(30);
/// Docker changes slowly; the overview does not need it more often.
pub const DOCKER_EVERY: Duration = Duration::from_secs(60);

#[derive(Clone, Debug, PartialEq)]
pub enum Update {
    Connecting,
    Online {
        system: String,
    },
    Sample(Sample),
    /// Docker signals from the latest list; empty when all is well or there
    /// is no Docker on the server.
    Docker(Vec<Problem>),
    /// The host key needs the user (unknown or changed): watching stops.
    HostKey(SshError),
    /// Retrying cannot help and would hurt (key rejected, not Linux): watching
    /// stops until the user asks for a retry.
    Halted(Message),
    /// Anything else: shown, then retried after `RETRY`.
    Failed(Message),
}

/// Loads the private key for each (re)connect; it is not kept in between.
/// Hands out a signer on each (re)connect; the key itself never leaves `vantly-secrets`.
pub type KeySource = Box<dyn Fn() -> Result<KeySigner, Message> + Send>;
pub type Report = Box<dyn Fn(Update) + Send>;

pub struct Monitor {
    _stop: watch::Sender<()>,
}

impl Monitor {
    /// A thread that cannot start (out of threads, a bad name) is reported
    /// as halted for this server instead of crashing the app.
    pub fn start(server: Server, key: KeySource, interval: Duration, report: Report) -> Self {
        let (stop, stopped) = watch::channel(());
        // `spawn` drops the closure on failure; the report is kept here so the
        // failure can still be told.
        let shared = Arc::new(Mutex::new(Some(report)));
        let inside = Arc::clone(&shared);
        // A NUL in the name would make `spawn` panic, not fail.
        let name = format!("metrics-{}", server.id).replace('\0', "");
        let started = std::thread::Builder::new().name(name).spawn(move || {
            let taken = inside.lock().unwrap_or_else(PoisonError::into_inner).take();
            if let Some(report) = taken {
                match ssh::runtime() {
                    Ok(runtime) => {
                        runtime.block_on(watch_server(server, key, interval, report, stopped))
                    }
                    Err(error) => report(Update::Halted(
                        Message::from(Text::MetricsThreadFailed)
                            .with("reason", Message::from(&error)),
                    )),
                }
            }
        });
        if let Err(error) = started {
            let taken = shared.lock().unwrap_or_else(PoisonError::into_inner).take();
            if let Some(report) = taken {
                report(Update::Halted(thread_failed(&error)));
            }
        }
        Self { _stop: stop }
    }
}

fn thread_failed(error: &std::io::Error) -> Message {
    Message::from(Text::MetricsThreadFailed).with("reason", Message::raw(error.to_string()))
}

enum Stop {
    HostKey(SshError),
    /// Each retry of a rejected key is one more failed sign-in in the
    /// server's log: fail2ban bans the Mac's IP after a few (5 in 10 minutes
    /// by default), and the terminal and forwards go with it.
    Halt(Message),
    Error(Message),
}

fn classify(error: SshError) -> Stop {
    match error {
        SshError::HostUnknown { .. } | SshError::HostChanged { .. } => Stop::HostKey(error),
        SshError::AuthRejected => Stop::Halt(error.into()),
        other => Stop::Error(other.into()),
    }
}

/// `changed()` only resolves once the `Monitor` is dropped.
async fn watch_server(
    server: Server,
    key: KeySource,
    interval: Duration,
    report: Report,
    mut stopped: watch::Receiver<()>,
) {
    // Shared with the thread that asks for the signer (see `signer`).
    let key = Arc::new(Mutex::new(key));
    loop {
        report(Update::Connecting);
        let stop = tokio::select! {
            _ = stopped.changed() => return,
            Err(stop) = session(&server, &key, interval, &report) => stop,
        };
        match stop {
            Stop::HostKey(error) => {
                report(Update::HostKey(error));
                let _ = stopped.changed().await;
                return;
            }
            Stop::Halt(message) => {
                report(Update::Halted(message));
                let _ = stopped.changed().await;
                return;
            }
            Stop::Error(message) => report(Update::Failed(message)),
        }
        tokio::select! {
            _ = stopped.changed() => return,
            _ = tokio::time::sleep(RETRY) => {}
        }
    }
}

async fn session(
    server: &Server,
    key: &Arc<Mutex<KeySource>>,
    interval: Duration,
    report: &Report,
) -> Result<Infallible, Stop> {
    let private = signer(key).await.map_err(Stop::Error)?;
    let connection = Connection::open(server, private).await.map_err(classify)?;
    let system = connection
        .run("uname -srm")
        .await
        .map(|output| output.text())
        .unwrap_or_default();
    report(Update::Online { system });
    let mut tracker = Tracker::default();
    let mut last = Instant::now();
    let mut docker_due = Instant::now();
    loop {
        let output = connection.run(COMMAND).await.map_err(classify)?;
        let now = Instant::now();
        let text = String::from_utf8_lossy(&output.stdout);
        let reading = guarded(|| parse(&text))
            .unwrap_or(Err(ReadingError::Malformed("parser")))
            .map_err(|error| match error {
                // No /proc will not appear by itself.
                ReadingError::NotLinux => Stop::Halt(error.into()),
                ReadingError::Malformed(_) => Stop::Error(error.into()),
            })?;
        let sample = guarded(AssertUnwindSafe(|| tracker.next(reading, now - last)))
            .ok_or_else(|| Stop::Error(ReadingError::Malformed("parser").into()))?;
        report(Update::Sample(sample));
        last = now;
        if now >= docker_due {
            docker_due = now + DOCKER_EVERY;
            report(Update::Docker(docker_problems(&connection).await));
        }
        tokio::time::sleep(interval).await;
    }
}

/// The server's output is untrusted: a bug in reading it fails this reading
/// (and the connection is retried) instead of killing the monitor thread.
fn guarded<T>(work: impl FnOnce() -> T + std::panic::UnwindSafe) -> Option<T> {
    catch_unwind(work).ok()
}

/// Asks for the signer on a thread of its own: the keychain may block for a
/// long time, and meanwhile `select!` in `watch_server` must still hear the
/// stop. A thread left waiting on a hung keychain ends with the call.
async fn signer(key: &Arc<Mutex<KeySource>>) -> Result<KeySigner, Message> {
    let (sender, receiver) = oneshot::channel();
    let key = Arc::clone(key);
    std::thread::Builder::new()
        .name("metrics-key".into())
        .spawn(move || {
            let key = key.lock().unwrap_or_else(PoisonError::into_inner);
            let _ = sender.send(key());
        })
        .map_err(|error| thread_failed(&error))?;
    receiver
        .await
        .unwrap_or_else(|_| Err(Text::OperationInterrupted.into()))
}

/// A slow or failing Docker is a Docker problem, not a lost server: the
/// metrics keep going, and a dead connection fails the next reading anyway.
async fn docker_problems(connection: &Connection) -> Vec<Problem> {
    match connection.run(&docker::list_command()).await {
        Ok(output) => {
            docker::problems_from(docker::parse(&String::from_utf8_lossy(&output.stdout)))
        }
        Err(error) => vec![Problem::Unavailable(error.into())],
    }
}
