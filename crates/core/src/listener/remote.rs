//! Listening on a server: sshd opens the port (a remote forward, `-R`), and
//! each client comes back to us as a channel over the SSH connection.
//! Nothing is installed or left on the server.

use super::{
    Command, Options, Peer, Reach, Update,
    exposure::{SOCKETS_COMMAND, exposure},
    serve::{Gone, idle, serve},
};
use crate::{
    metrics::KeySource,
    servers::Server,
    ssh::{Connection, RemoteForwards, SshError},
};
use std::{
    net::{IpAddr, Ipv4Addr, SocketAddr},
    time::Duration,
};
use tokio::sync::mpsc;
use vantly_i18n::{Message, Text};

/// Clients sshd has handed over that wait for their turn (`keep`).
const WAITING: usize = 16;
const HEARTBEAT: Duration = Duration::from_secs(2);
const CHECK_TIMEOUT: Duration = Duration::from_secs(5);

pub(super) async fn run_remote(
    server: Server,
    key: KeySource,
    options: Options,
    updates: mpsc::Sender<Update>,
    mut commands: mpsc::UnboundedReceiver<Command>,
) -> Result<(), Message> {
    match listen(&server, &key, options, &updates, &mut commands).await {
        Ok(result) => result,
        Err(Gone) => Ok(()),
    }
}

fn describe(error: SshError) -> Message {
    match error {
        SshError::HostUnknown { .. } => Text::HostKeyNotConfirmed.into(),
        other => other.into(),
    }
}

async fn listen(
    server: &Server,
    key: &KeySource,
    options: Options,
    updates: &mpsc::Sender<Update>,
    commands: &mut mpsc::UnboundedReceiver<Command>,
) -> Result<Result<(), Message>, Gone> {
    let private = match key() {
        Ok(private) => private,
        Err(message) => return Ok(Err(message)),
    };
    let (forwards, mut waiting) = RemoteForwards::new(WAITING);
    let connection =
        match Connection::open_with_forwards(server, private, Some(forwards.clone())).await {
            Ok(connection) => connection,
            Err(error) => return Ok(Err(describe(error))),
        };
    let (address, ip) = match options.reach {
        Reach::Loopback => ("127.0.0.1", IpAddr::V4(Ipv4Addr::LOCALHOST)),
        Reach::Everywhere => ("0.0.0.0", IpAddr::V4(Ipv4Addr::UNSPECIFIED)),
    };
    // Allowed before asking: the first client may come at once.
    forwards.allow(options.port);
    if let Err(error) = connection.remote_listen_on(address, options.port).await {
        return Ok(Err(Message::from(Text::ServerPortRefused)
            .with("port", options.port)
            .with("reason", error)));
    }
    let listening = Update::Listening(SocketAddr::new(ip, options.port));
    updates.send(listening).await.map_err(|_| Gone)?;
    let found = match connection.run_within(SOCKETS_COMMAND, CHECK_TIMEOUT).await {
        Ok(output) => exposure(&String::from_utf8_lossy(&output.stdout), options.port),
        Err(_) => super::Exposure::Unknown,
    };
    updates
        .send(Update::Exposure(found))
        .await
        .map_err(|_| Gone)?;

    let mut heartbeat = tokio::time::interval(HEARTBEAT);
    loop {
        let client = tokio::select! {
            client = waiting.recv() => match client {
                Some(client) => client,
                None => return Ok(Err(Text::ConnectionLost.into())),
            },
            command = commands.recv() => {
                idle(command)?;
                continue;
            }
            _ = heartbeat.tick() => {
                if connection.is_closed() {
                    return Ok(Err(Text::ConnectionLost.into()));
                }
                continue;
            }
        };
        // Like `nc -l`: one client closes the port, so nobody else gets in.
        if !options.keep {
            forwards.forbid(options.port);
            let _ = connection.remote_unlisten(address, options.port).await;
        }
        let peer = Peer {
            host: client.peer_host,
            port: u16::try_from(client.peer_port).unwrap_or(0),
        };
        serve(client.channel.into_stream(), peer, updates, commands).await?;
        if !options.keep {
            return Ok(Ok(()));
        }
    }
}
