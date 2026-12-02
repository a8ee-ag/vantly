//! One SSH connection per server carrying all its running rules, on its own
//! thread. Dropping `Tunnel` closes the listeners and the connection.

use super::{Kind, Rule, socks};
use crate::{
    metrics::KeySource,
    servers::Server,
    ssh::{self, Connection, Forwarded, RemoteForwards, SshError},
};
use std::{collections::HashMap, sync::Arc, time::Duration};
use tokio::{
    io::copy_bidirectional,
    net::{TcpListener, TcpStream},
    sync::{Semaphore, watch},
};
use vantly_i18n::{Message, Text};

pub const RETRY: Duration = Duration::from_secs(30);
const HEARTBEAT: Duration = Duration::from_secs(2);
/// Pause before binding a taken port again.
const BIND_RETRY: Duration = if cfg!(test) {
    Duration::from_millis(100)
} else {
    Duration::from_secs(5)
};
/// Pause after a failed `accept` before trying again.
const ACCEPT_PAUSE: Duration = Duration::from_millis(500);
/// Connections the server opened back that wait to be picked up.
const REMOTE_QUEUE: usize = 16;
/// Remote-forward connections served at once, per server.
const MAX_REMOTE_CONNECTIONS: usize = 64;
/// Opening one channel or one connection to a target. A server that never
/// answers must not keep the client's socket and a task forever.
const OPEN_TIMEOUT: Duration = Duration::from_secs(10);

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RuleState {
    Connecting,
    Running,
    Failed(Message),
}

/// `(rule id, state)`; called from the tunnel's tasks.
pub type Report = Arc<dyn Fn(&str, RuleState) + Send + Sync>;

pub struct Tunnel {
    _stop: watch::Sender<()>,
}

impl Tunnel {
    pub fn start(server: Server, key: KeySource, rules: Vec<Rule>, report: Report) -> Self {
        let (stop, stopped) = watch::channel(());
        // A NUL in a thread name panics in `spawn`; the id comes from a file.
        let name = format!("forward-{}", server.id.replace('\0', ""));
        let (ids, fallback) = (
            rules.iter().map(|r| r.id.clone()).collect::<Vec<_>>(),
            report.clone(),
        );
        let started = std::thread::Builder::new()
            .name(name)
            .spawn(move || match ssh::runtime() {
                Ok(runtime) => runtime.block_on(watch_server(server, key, rules, report, stopped)),
                Err(error) => {
                    let message = Message::from(Text::ForwardStartFailed)
                        .with("reason", Message::from(&error));
                    report_all(&rules, &report, RuleState::Failed(message));
                }
            });
        // No thread (out of threads or memory): the rules say so, the app stays up.
        if let Err(error) = started {
            let message = Message::from(Text::ForwardStartFailed).with("reason", error.to_string());
            for id in ids {
                fallback(&id, RuleState::Failed(message.clone()));
            }
        }
        Self { _stop: stop }
    }
}

enum Stop {
    /// Needs the user (host key, rejected key): no retries until the rule
    /// is switched off and on or the server changes.
    Halt(Message),
    Error(Message),
}

fn classify(error: SshError) -> Stop {
    match error {
        SshError::HostUnknown { .. } => Stop::Halt(Text::HostKeyNotConfirmed.into()),
        SshError::HostChanged { .. } => Stop::Halt(error.into()),
        // Retrying a rejected key is one more failed sign-in for fail2ban.
        SshError::AuthRejected => {
            Stop::Halt(Message::from(Text::ForwardHalted).with("reason", Message::from(error)))
        }
        other => Stop::Error(other.into()),
    }
}

fn report_all(rules: &[Rule], report: &Report, state: RuleState) {
    for rule in rules {
        report(&rule.id, state.clone());
    }
}

/// `changed()` only resolves once the `Tunnel` is dropped.
async fn watch_server(
    server: Server,
    key: KeySource,
    rules: Vec<Rule>,
    report: Report,
    mut stopped: watch::Receiver<()>,
) {
    loop {
        report_all(&rules, &report, RuleState::Connecting);
        let stop = tokio::select! {
            _ = stopped.changed() => return,
            stop = serve(&server, &key, &rules, &report) => stop,
        };
        match stop {
            Stop::Halt(message) => {
                report_all(&rules, &report, RuleState::Failed(message));
                let _ = stopped.changed().await;
                return;
            }
            Stop::Error(message) => report_all(
                &rules,
                &report,
                RuleState::Failed(Message::from(Text::RetrySoon).with("reason", message)),
            ),
        }
        tokio::select! {
            _ = stopped.changed() => return,
            _ = tokio::time::sleep(RETRY) => {}
        }
    }
}

fn bind_error(port: u16, error: &std::io::Error) -> Message {
    let text = match error.kind() {
        std::io::ErrorKind::AddrInUse => Text::MacPortBusy,
        std::io::ErrorKind::PermissionDenied => Text::MacPortDenied,
        _ => {
            return Message::from(Text::MacPortError)
                .with("port", port)
                .with("reason", error.to_string());
        }
    };
    Message::from(text).with("port", port)
}

/// Runs until the connection is lost; per-rule problems only mark that rule.
async fn serve(server: &Server, key: &KeySource, rules: &[Rule], report: &Report) -> Stop {
    let private = match key() {
        Ok(private) => private,
        Err(message) => return Stop::Error(message),
    };
    let (forwards, mut inbox) = RemoteForwards::new(REMOTE_QUEUE);
    let connection =
        match Connection::open_with_forwards(server, private, Some(forwards.clone())).await {
            Ok(connection) => Arc::new(connection),
            Err(error) => return classify(error),
        };
    // Listener tasks end with this set; open connections end with the runtime.
    let mut tasks = tokio::task::JoinSet::new();
    let mut remote_targets = HashMap::<u32, (String, u16)>::new();
    for rule in rules {
        match &rule.kind {
            Kind::Local {
                local_port,
                remote_host,
                remote_port,
            } => {
                let (id, report, connection) =
                    (rule.id.clone(), report.clone(), connection.clone());
                let (port, host, remote_port) = (*local_port, remote_host.clone(), *remote_port);
                tasks.spawn(async move {
                    let listener = listen(port, &id, &report).await;
                    serve_local(listener, connection, host, remote_port).await;
                });
            }
            Kind::Socks { local_port } => {
                let (id, report, connection) =
                    (rule.id.clone(), report.clone(), connection.clone());
                let port = *local_port;
                tasks.spawn(async move {
                    let listener = listen(port, &id, &report).await;
                    serve_socks(listener, connection).await;
                });
            }
            Kind::Remote {
                remote_port,
                local_host,
                local_port,
            } => {
                // Allowed before asking: the first connection may come at once.
                forwards.allow(*remote_port);
                match connection.remote_listen(*remote_port).await {
                    Ok(()) => {
                        report(&rule.id, RuleState::Running);
                        remote_targets
                            .insert(u32::from(*remote_port), (local_host.clone(), *local_port));
                    }
                    Err(error) => {
                        forwards.forbid(*remote_port);
                        report(
                            &rule.id,
                            RuleState::Failed(
                                Message::from(Text::ServerPortRefused)
                                    .with("port", *remote_port)
                                    .with("reason", error),
                            ),
                        );
                    }
                }
            }
        }
    }
    let remote_slots = Arc::new(Semaphore::new(MAX_REMOTE_CONNECTIONS));
    let mut heartbeat = tokio::time::interval(HEARTBEAT);
    loop {
        tokio::select! {
            Some(forwarded) = inbox.recv() => {
                let Some((host, port)) = remote_targets.get(&forwarded.port).cloned() else {
                    continue;
                };
                // Over the limit the channel is dropped, which closes it.
                if let Ok(slot) = remote_slots.clone().try_acquire_owned() {
                    tokio::spawn(async move {
                        serve_remote(forwarded, host, port).await;
                        drop(slot);
                    });
                }
            }
            _ = heartbeat.tick() => {
                if connection.is_closed() {
                    return Stop::Error(Text::ConnectionLost.into());
                }
            }
        }
    }
}

/// A channel to `host:port` as the server sees it, or `None` when refused
/// or not answered within `OPEN_TIMEOUT`.
async fn open_channel(
    connection: &Connection,
    host: &str,
    port: u16,
    origin: u16,
) -> Option<russh::Channel<russh::client::Msg>> {
    tokio::time::timeout(OPEN_TIMEOUT, connection.direct_tcpip(host, port, origin))
        .await
        .ok()?
        .ok()
}

async fn bridge(mut socket: TcpStream, channel: russh::Channel<russh::client::Msg>) {
    let mut stream = channel.into_stream();
    let _ = copy_bidirectional(&mut socket, &mut stream).await;
}

/// Binds the Mac's loopback port, trying again while it is taken: another
/// app may let it go, and a rule just edited may start before its previous
/// tunnel has freed the port. Ends with the tunnel (it runs in its task set).
async fn listen(port: u16, rule_id: &str, report: &Report) -> TcpListener {
    loop {
        match TcpListener::bind(("127.0.0.1", port)).await {
            Ok(listener) => {
                report(rule_id, RuleState::Running);
                return listener;
            }
            Err(error) => {
                report(rule_id, RuleState::Failed(bind_error(port, &error)));
                tokio::time::sleep(BIND_RETRY).await;
            }
        }
    }
}

/// The next client of a listener. A failed `accept` is not the end: the
/// usual cause is running out of file descriptors (a browser opening many
/// connections through SOCKS), which passes once some close. Ending the loop
/// would leave the rule shown as running while nothing is accepted.
async fn next_client(listener: &TcpListener) -> (TcpStream, std::net::SocketAddr) {
    loop {
        match listener.accept().await {
            Ok(client) => return client,
            Err(_) => tokio::time::sleep(ACCEPT_PAUSE).await,
        }
    }
}

async fn serve_local(listener: TcpListener, connection: Arc<Connection>, host: String, port: u16) {
    loop {
        let (socket, peer) = next_client(&listener).await;
        let connection = connection.clone();
        let host = host.clone();
        tokio::spawn(async move {
            // A refused target just closes this one client connection.
            if let Some(channel) = open_channel(&connection, &host, port, peer.port()).await {
                bridge(socket, channel).await;
            }
        });
    }
}

async fn serve_socks(listener: TcpListener, connection: Arc<Connection>) {
    loop {
        let (mut socket, peer) = next_client(&listener).await;
        let connection = connection.clone();
        tokio::spawn(async move {
            let Ok((host, port)) = socks::accept(&mut socket).await else {
                return;
            };
            match open_channel(&connection, &host, port, peer.port()).await {
                Some(channel) => {
                    socks::reply(&mut socket, 0).await;
                    bridge(socket, channel).await;
                }
                None => socks::reply(&mut socket, 5).await,
            }
        });
    }
}

async fn serve_remote(forwarded: Forwarded, host: String, port: u16) {
    let connect = TcpStream::connect((host.as_str(), port));
    if let Ok(Ok(socket)) = tokio::time::timeout(OPEN_TIMEOUT, connect).await {
        bridge(socket, forwarded.channel).await;
    }
}
