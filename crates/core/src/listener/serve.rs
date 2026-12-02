//! One client's conversation over any byte stream: a TCP socket on the Mac
//! or an SSH channel from a server. Reads go to the screen as they come;
//! what the user sends goes to the client.

use super::{Command, Direction, Event, MAX_CHUNK, Peer, Update};
use std::time::SystemTime;
use tokio::{
    io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt},
    sync::mpsc,
};

/// The screen stopped taking updates: nobody is left to show anything to.
pub(super) struct Gone;

pub(super) async fn report(updates: &mpsc::Sender<Update>, event: Event) -> Result<(), Gone> {
    updates
        .send(Update::Event(SystemTime::now(), event))
        .await
        .map_err(|_| Gone)
}

/// Until the client leaves, `Close` is asked or the screen goes away.
pub(super) async fn serve<S: AsyncRead + AsyncWrite + Unpin>(
    stream: S,
    peer: Peer,
    updates: &mpsc::Sender<Update>,
    commands: &mut mpsc::UnboundedReceiver<Command>,
) -> Result<(), Gone> {
    let (mut reader, mut writer) = tokio::io::split(stream);
    report(updates, Event::Connected(peer)).await?;
    let mut buffer = vec![0u8; MAX_CHUNK];
    loop {
        tokio::select! {
            read = reader.read(&mut buffer) => match read {
                // End of stream or a reset: the client is gone either way.
                Ok(0) | Err(_) => break,
                // Waits while the screen is behind; meanwhile nothing is read.
                Ok(n) => report(updates, Event::Data(Direction::In, buffer[..n].to_vec())).await?,
            },
            command = commands.recv() => match command {
                Some(Command::Send(bytes)) => {
                    if writer.write_all(&bytes).await.is_err() || writer.flush().await.is_err() {
                        break;
                    }
                    report(updates, Event::Data(Direction::Out, bytes)).await?;
                }
                Some(Command::Close) | None => break,
            },
        }
    }
    let _ = writer.shutdown().await;
    report(updates, Event::Disconnected).await
}

/// While nobody is connected, sends have no one to go to: they are dropped,
/// not kept for whoever connects next.
pub(super) fn idle(command: Option<Command>) -> Result<(), Gone> {
    command.map(|_| ()).ok_or(Gone)
}
