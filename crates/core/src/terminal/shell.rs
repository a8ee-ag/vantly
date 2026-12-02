//! One interactive shell per server on its own thread. Dropping `Shell`
//! closes the connection.
//!
//! Output has back pressure: events go through a short bounded queue, and
//! while the screen is behind the shell stops reading, so SSH flow control
//! pauses the server. `cat` of a huge log or `yes` can't grow memory without
//! bound; typing (Ctrl+C) still gets through between chunks.

use super::stream::{Settle, Utf8Stream};
use crate::{
    metrics::KeySource,
    servers::Server,
    ssh::{self, Connection, SshError},
};
use russh::ChannelMsg;
use std::time::Instant;
use tokio::sync::{mpsc, watch};
use vantly_i18n::{Message, Text};

#[derive(Clone, Debug, PartialEq)]
pub enum Event {
    Connected,
    Output(String),
    /// The login banner has settled: wipe the screen, keep the prompt line.
    Clear,
    /// The shell is over: `None` when it exited, otherwise why it failed.
    Ended(Option<Message>),
}

#[derive(Debug)]
pub enum Input {
    Data(Vec<u8>),
    Resize { cols: u32, rows: u32 },
}

/// What the shell reports, in order. Take events promptly: when the queue is
/// full the shell waits.
pub type Events = mpsc::Receiver<Event>;

/// Events waiting for the screen; past this the shell stops reading.
const EVENT_QUEUE: usize = 32;

pub struct Shell {
    input: mpsc::UnboundedSender<Input>,
    _stop: watch::Sender<()>,
}

impl Shell {
    pub fn start(server: Server, key: KeySource, cols: u32, rows: u32) -> (Self, Events) {
        let (input, inbox) = mpsc::unbounded_channel();
        let (events, receiver) = mpsc::channel(EVENT_QUEUE);
        let (stop, mut stopped) = watch::channel(());
        let fallback = events.clone();
        let started = std::thread::Builder::new()
            .name(thread_name("shell", &server.id))
            .spawn(move || {
                let runtime = match ssh::runtime() {
                    Ok(runtime) => runtime,
                    Err(error) => {
                        let message = Message::from(Text::ShellStartFailed)
                            .with("reason", Message::from(&error));
                        let _ = events.blocking_send(Event::Ended(Some(message)));
                        return;
                    }
                };
                runtime.block_on(async move {
                    tokio::select! {
                        // Closed by the app: nothing left to tell.
                        _ = stopped.changed() => {}
                        result = run(&server, &key, cols, rows, &events, inbox) => {
                            let _ = events.send(Event::Ended(result.err())).await;
                        }
                    }
                });
            });
        // No thread (out of threads or memory): the tab says so, the app stays up.
        if let Err(error) = started {
            let message = Message::from(Text::ShellStartFailed).with("reason", error.to_string());
            let _ = fallback.try_send(Event::Ended(Some(message)));
        }
        (Self { input, _stop: stop }, receiver)
    }

    pub fn send(&self, input: Input) {
        let _ = self.input.send(input);
    }
}

/// A thread name without NUL: `Builder::spawn` panics on one, and a server
/// id comes from a file.
pub(super) fn thread_name(prefix: &str, id: &str) -> String {
    format!("{prefix}-{}", id.replace('\0', ""))
}

fn describe(error: SshError) -> Message {
    match error {
        SshError::HostUnknown { .. } => Text::HostKeyNotConfirmed.into(),
        other => other.into(),
    }
}

async fn run(
    server: &Server,
    key: &KeySource,
    cols: u32,
    rows: u32,
    events: &mpsc::Sender<Event>,
    mut inbox: mpsc::UnboundedReceiver<Input>,
) -> Result<(), Message> {
    let private = key()?;
    let connection = Connection::open(server, private).await.map_err(describe)?;
    let channel = connection.shell(cols, rows).await.map_err(describe)?;
    // The screen went away: nobody to show the shell to.
    let gone = || Message::from(Text::SessionEnded);
    events.send(Event::Connected).await.map_err(|_| gone())?;
    let (mut reader, writer) = channel.split();
    let mut text = Utf8Stream::default();
    let mut settle = Settle::new(Instant::now());
    let failed = |e: russh::Error| Message::from(Text::SshProtocol).with("reason", e.to_string());
    loop {
        let wake = settle.deadline();
        let sleep = tokio::time::sleep_until(tokio::time::Instant::from_std(
            wake.unwrap_or_else(Instant::now),
        ));
        tokio::select! {
            message = reader.wait() => match message {
                Some(ChannelMsg::Data { data }) | Some(ChannelMsg::ExtendedData { data, .. }) => {
                    settle.output(Instant::now());
                    let chunk = text.push(&data);
                    if !chunk.is_empty() {
                        // Waits while the screen is behind; meanwhile nothing
                        // is read, and the SSH window pauses the server.
                        events.send(Event::Output(chunk)).await.map_err(|_| gone())?;
                    }
                }
                Some(ChannelMsg::Close) | None => break,
                Some(_) => {}
            },
            input = inbox.recv() => match input {
                Some(Input::Data(bytes)) => {
                    settle.input();
                    writer.data(&bytes[..]).await.map_err(failed)?;
                }
                Some(Input::Resize { cols, rows }) => {
                    writer.window_change(cols, rows, 0, 0).await.map_err(failed)?;
                }
                None => break,
            },
            _ = sleep, if wake.is_some() => {
                if settle.fire(Instant::now()) {
                    events.send(Event::Clear).await.map_err(|_| gone())?;
                }
            }
        }
    }
    connection.close().await;
    Ok(())
}
