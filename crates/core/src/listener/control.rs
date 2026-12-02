//! A running listener as the screen sees it: what to listen on, commands
//! in, updates out. Each listener has its own thread; dropping `Listener`
//! closes the port and the client with it.
//!
//! Updates go through a short bounded queue, as in the terminal: while the
//! screen is behind, nothing more is read, and TCP slows the client down.

use super::{Event, Exposure, local::run_local, remote::run_remote};
use crate::{metrics::KeySource, servers::Server, ssh};
use std::{future::Future, net::SocketAddr, time::SystemTime};
use tokio::sync::{mpsc, watch};
use vantly_i18n::{Message, Text};

/// Who may connect: this Mac only, or every network it is on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Reach {
    Loopback,
    Everywhere,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Options {
    pub reach: Reach,
    /// 0 lets the system pick a free port (tests).
    pub port: u16,
    /// `nc -k`: after a client leaves, wait for the next one.
    pub keep: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Command {
    /// Bytes for the client; dropped when nobody is connected.
    Send(Vec<u8>),
    /// Disconnect the client (with `keep`, wait for the next one).
    Close,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Update {
    /// The port is open; the address the system gave it (on a server: the
    /// address asked for, see `Exposure`).
    Listening(SocketAddr),
    /// On a server only: where sshd really opened the port.
    Exposure(Exposure),
    Event(SystemTime, Event),
    /// Over: `None` after the only client (no `keep`), else why it failed.
    Stopped(Option<Message>),
}

/// What the listener reports, in order. Take updates promptly: when the
/// queue is full the listener stops reading.
pub type Updates = mpsc::Receiver<Update>;

const UPDATE_QUEUE: usize = 32;

pub struct Listener {
    commands: mpsc::UnboundedSender<Command>,
    _stop: watch::Sender<()>,
}

impl Listener {
    /// Listens on this Mac.
    pub fn local(options: Options) -> (Self, Updates) {
        Self::spawn(
            format!("listen-{}", options.port),
            move |updates, commands| run_local(options, updates, commands),
        )
    }

    /// Listens on `server`: sshd opens the port, clients come over SSH.
    pub fn remote(server: Server, key: KeySource, options: Options) -> (Self, Updates) {
        // A NUL in a thread name panics in `spawn`; the id comes from a file.
        let name = format!("listen-{}-{}", server.id.replace('\0', ""), options.port);
        Self::spawn(name, move |updates, commands| {
            run_remote(server, key, options, updates, commands)
        })
    }

    fn spawn<F, Work>(name: String, run: F) -> (Self, Updates)
    where
        F: FnOnce(mpsc::Sender<Update>, mpsc::UnboundedReceiver<Command>) -> Work + Send + 'static,
        Work: Future<Output = Result<(), Message>>,
    {
        let (commands, inbox) = mpsc::unbounded_channel();
        let (updates, receiver) = mpsc::channel(UPDATE_QUEUE);
        let (stop, mut stopped) = watch::channel(());
        let fallback = updates.clone();
        let started = std::thread::Builder::new().name(name).spawn(move || {
            let runtime = match ssh::runtime() {
                Ok(runtime) => runtime,
                Err(error) => {
                    let message = Message::from(Text::ListenerStartFailed)
                        .with("reason", Message::from(&error));
                    let _ = updates.blocking_send(Update::Stopped(Some(message)));
                    return;
                }
            };
            runtime.block_on(async move {
                tokio::select! {
                    // Closed by the app: nothing left to tell.
                    _ = stopped.changed() => {}
                    result = run(updates.clone(), inbox) => {
                        let _ = updates.send(Update::Stopped(result.err())).await;
                    }
                }
            });
        });
        // No thread (out of threads or memory): the tab says so, the app stays up.
        if let Err(error) = started {
            let message =
                Message::from(Text::ListenerStartFailed).with("reason", error.to_string());
            let _ = fallback.try_send(Update::Stopped(Some(message)));
        }
        (
            Self {
                commands,
                _stop: stop,
            },
            receiver,
        )
    }

    pub fn send(&self, command: Command) {
        let _ = self.commands.send(command);
    }
}
