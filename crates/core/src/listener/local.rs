//! Listening on this Mac, like `nc -l` (and `nc -lk` with `keep`).

use super::{
    Command, Options, Peer, Reach, Update,
    serve::{Gone, idle, serve},
};
use std::{net::Ipv4Addr, time::Duration};
use tokio::{net::TcpListener, sync::mpsc};
use vantly_i18n::{Message, Text};

/// Pause after a failed `accept` (usually out of file descriptors).
const ACCEPT_PAUSE: Duration = Duration::from_millis(500);

pub(super) async fn run_local(
    options: Options,
    updates: mpsc::Sender<Update>,
    mut commands: mpsc::UnboundedReceiver<Command>,
) -> Result<(), Message> {
    match listen(options, &updates, &mut commands).await {
        Ok(result) => result,
        Err(Gone) => Ok(()),
    }
}

async fn listen(
    options: Options,
    updates: &mpsc::Sender<Update>,
    commands: &mut mpsc::UnboundedReceiver<Command>,
) -> Result<Result<(), Message>, Gone> {
    let ip = match options.reach {
        Reach::Loopback => Ipv4Addr::LOCALHOST,
        Reach::Everywhere => Ipv4Addr::UNSPECIFIED,
    };
    let socket = match TcpListener::bind((ip, options.port)).await {
        Ok(socket) => socket,
        Err(error) => return Ok(Err(bind_error(options.port, &error))),
    };
    let address = match socket.local_addr() {
        Ok(address) => address,
        Err(error) => return Ok(Err(bind_error(options.port, &error))),
    };
    updates
        .send(Update::Listening(address))
        .await
        .map_err(|_| Gone)?;
    let mut socket = Some(socket);
    while let Some(open) = socket.as_ref() {
        let (stream, peer) = tokio::select! {
            accepted = open.accept() => match accepted {
                Ok(client) => client,
                Err(_) => {
                    tokio::time::sleep(ACCEPT_PAUSE).await;
                    continue;
                }
            },
            command = commands.recv() => {
                idle(command)?;
                continue;
            }
        };
        // Like `nc -l`: with one client the port closes at once, so nobody
        // else gets in. With `keep` the rest wait in the socket's queue.
        if !options.keep {
            socket = None;
        }
        let peer = Peer {
            host: peer.ip().to_string(),
            port: peer.port(),
        };
        serve(stream, peer, updates, commands).await?;
    }
    Ok(Ok(()))
}

fn bind_error(port: u16, error: &std::io::Error) -> Message {
    match error.kind() {
        std::io::ErrorKind::AddrInUse => Message::from(Text::MacPortBusy).with("port", port),
        std::io::ErrorKind::PermissionDenied if port < 1024 => {
            Message::from(Text::ListenerLowPort).with("port", port)
        }
        std::io::ErrorKind::PermissionDenied => {
            Message::from(Text::MacPortDenied).with("port", port)
        }
        _ => Message::from(Text::MacPortError)
            .with("port", port)
            .with("reason", error.to_string()),
    }
}
