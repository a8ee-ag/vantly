//! Listener tabs for the whole app, like the terminal: they keep running in
//! any section and all close when the app locks, taking their conversations
//! with them. Nothing here is written to disk.

use super::{Command, Conversation, Event, Exposure, Listener, Options, Peer, Update, Updates};
use crate::{
    desktop::Session,
    i18n::Message,
    servers::{Server, fleet::key_source},
    ssh::SshError,
};
use dioxus::{
    core::{Task, spawn_forever},
    prelude::*,
};
use std::{collections::HashMap, net::SocketAddr, time::SystemTime};

/// Updates applied in one go: a busy client does not redraw per piece.
const BATCH: usize = 64;

#[derive(Clone, Debug, PartialEq)]
pub enum Place {
    Mac,
    Server(Server),
}

#[derive(Clone, Debug, PartialEq)]
pub enum Status {
    Starting,
    /// Open since `SystemTime`, on the address the listener reported.
    Open(SocketAddr, SystemTime),
    /// `None`: stopped by the user or after its only client.
    Stopped(Option<Message>),
}

#[derive(Clone, Debug)]
pub struct Tab {
    pub id: u64,
    pub place: Place,
    pub options: Options,
    pub status: Status,
    /// On a server: where sshd really opened the port.
    pub exposure: Option<Exposure>,
    pub client: Option<Peer>,
    /// The last address the port was open on; kept after a stop (`.pcap`).
    pub address: Option<SocketAddr>,
    /// When the port first opened: times on screen count from here.
    pub opened: Option<SystemTime>,
    pub talk: Conversation,
    /// Data came while another tab was shown.
    pub unread: bool,
}

struct Running {
    listener: Listener,
    task: Task,
}

/// Shared through context. All signals belong to the root scope: updates
/// arrive in tasks owned by the root (`spawn_forever`), not by a screen.
#[derive(Clone, Copy)]
pub struct Listeners {
    pub tabs: Signal<Vec<Tab>>,
    pub active: Signal<Option<u64>>,
    running: Signal<HashMap<u64, Running>>,
    next_id: Signal<u64>,
    session: Session,
}

pub fn use_listeners(session: Session) -> Listeners {
    let listeners = use_context_provider(|| Listeners {
        tabs: Signal::new_in_scope(Vec::new(), ScopeId::ROOT),
        active: Signal::new_in_scope(None, ScopeId::ROOT),
        running: Signal::new_in_scope(HashMap::new(), ScopeId::ROOT),
        next_id: Signal::new_in_scope(0, ScopeId::ROOT),
        session,
    });
    // Locking closes every listener and forgets every conversation.
    use_effect(move || {
        if session.read().is_none() {
            listeners.close_all();
        }
    });
    listeners
}

impl Listeners {
    /// A new tab, shown at once, already starting.
    pub fn open(mut self, place: Place, options: Options) {
        let id = *self.next_id.peek();
        self.next_id.set(id + 1);
        self.tabs.write().push(Tab {
            id,
            place,
            options,
            status: Status::Starting,
            exposure: None,
            client: None,
            address: None,
            opened: None,
            talk: Conversation::default(),
            unread: false,
        });
        self.active.set(Some(id));
        self.start(id);
    }

    /// Starts (or restarts) a tab's listener with its saved place and options.
    pub fn start(mut self, id: u64) {
        self.halt(id);
        let Some((place, options)) = self.with_tab(id, |tab| {
            tab.status = Status::Starting;
            tab.exposure = None;
            tab.client = None;
            (tab.place.clone(), tab.options)
        }) else {
            return;
        };
        let started = match place {
            Place::Mac => Ok(Listener::local(options)),
            Place::Server(server) => match (self.session.peek().clone(), server.key_id.clone()) {
                (Some(session), Some(key_id)) => Ok(Listener::remote(
                    server,
                    key_source(session, key_id),
                    options,
                )),
                (None, _) => return,
                (_, None) => Err(Message::from(SshError::NoKey)),
            },
        };
        match started {
            Ok((listener, updates)) => {
                let task = spawn_forever(pump(self, id, updates));
                self.running.write().insert(id, Running { listener, task });
            }
            Err(message) => {
                self.with_tab(id, |tab| tab.status = Status::Stopped(Some(message)));
            }
        }
    }

    /// Closes the port and the client; the conversation stays on screen.
    pub fn stop(self, id: u64) {
        self.halt(id);
        self.with_tab(id, |tab| {
            tab.client = None;
            if !matches!(tab.status, Status::Stopped(_)) {
                tab.status = Status::Stopped(None);
            }
        });
    }

    pub fn close(mut self, id: u64) {
        self.halt(id);
        self.tabs.write().retain(|tab| tab.id != id);
        if *self.active.peek() == Some(id) {
            let last = self.tabs.peek().last().map(|tab| tab.id);
            self.active.set(last);
        }
    }

    pub fn activate(mut self, id: u64) {
        self.active.set(Some(id));
        self.with_tab(id, |tab| tab.unread = false);
    }

    pub fn send(self, id: u64, command: Command) {
        if let Some(running) = self.running.peek().get(&id) {
            running.listener.send(command);
        }
    }

    fn close_all(mut self) {
        for (_, running) in self.running.write().drain() {
            running.task.cancel();
        }
        if !self.tabs.peek().is_empty() {
            self.tabs.write().clear();
            self.active.set(None);
        }
    }

    /// Ends the listener thread and its update task, if any.
    fn halt(mut self, id: u64) {
        if self.running.peek().contains_key(&id)
            && let Some(running) = self.running.write().remove(&id)
        {
            running.task.cancel();
        }
    }

    fn with_tab<T>(mut self, id: u64, change: impl FnOnce(&mut Tab) -> T) -> Option<T> {
        self.tabs
            .write()
            .iter_mut()
            .find(|tab| tab.id == id)
            .map(change)
    }
}

/// Moves a listener's updates into its tab until the listener ends.
async fn pump(listeners: Listeners, id: u64, mut updates: Updates) {
    while let Some(first) = updates.recv().await {
        let mut batch = vec![first];
        while batch.len() < BATCH {
            match updates.try_recv() {
                Ok(update) => batch.push(update),
                Err(_) => break,
            }
        }
        let shown = *listeners.active.peek() == Some(id);
        let mut tabs = listeners.tabs;
        let mut all = tabs.write();
        let Some(tab) = all.iter_mut().find(|tab| tab.id == id) else {
            return;
        };
        for update in batch {
            apply(tab, update, shown);
        }
    }
}

fn apply(tab: &mut Tab, update: Update, shown: bool) {
    match update {
        Update::Listening(address) => {
            let now = SystemTime::now();
            tab.status = Status::Open(address, now);
            tab.address = Some(address);
            tab.opened.get_or_insert(now);
        }
        Update::Exposure(found) => tab.exposure = Some(found),
        Update::Event(at, event) => {
            match &event {
                Event::Connected(peer) => tab.client = Some(peer.clone()),
                Event::Disconnected => tab.client = None,
                Event::Data(..) => tab.unread |= !shown,
            }
            tab.talk.push(at, event);
        }
        Update::Stopped(message) => {
            tab.status = Status::Stopped(message);
            tab.client = None;
        }
    }
}

#[cfg(test)]
#[path = "tests/manager.rs"]
mod tests;
