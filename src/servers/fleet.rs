//! The server list and its live metrics for the whole app: loaded on unlock,
//! watched while the app is unlocked, whatever section is on screen.

use crate::{
    desktop::Session,
    i18n::{Message, Text},
    metrics::{KeySource, Monitor, Report, ServerMetrics, Update},
    servers::{Server, ServerStore},
    settings::Settings,
};
use dioxus::prelude::*;
use std::{cell::RefCell, collections::HashMap, rc::Rc, time::Duration};
use vantly_platform::Keychain;
use vantly_secrets::{Keyring, SessionKey};

/// Shared through context; every field is a signal.
#[derive(Clone, Copy)]
pub struct Fleet {
    pub servers: Signal<Vec<Server>>,
    /// Set when `servers.json` cannot be read: saving stays off.
    pub load_error: Signal<Option<Message>>,
    pub metrics: Signal<HashMap<String, ServerMetrics>>,
    /// Bumped by "Retry": a stopped monitor starts again with a new count.
    pub retries: Signal<HashMap<String, u64>>,
}

impl Fleet {
    /// Starts watching a server again after it was halted (key rejected, not Linux).
    pub fn retry(mut self, server_id: &str) {
        *self
            .retries
            .write()
            .entry(server_id.to_owned())
            .or_default() += 1;
    }
}

/// Fields that define the connection; renaming a server keeps its monitor.
fn connection_fields(server: &Server) -> impl PartialEq + use<'_> {
    (
        &server.host,
        server.port,
        &server.user,
        &server.key_id,
        &server.host_key,
    )
}

/// A signer on each (re)connect, while the session is open.
pub(crate) fn key_source(session: SessionKey, key_id: String) -> KeySource {
    Box::new(move || {
        Keyring::new(&Keychain)
            .signer(&session, &key_id)
            .map_err(Message::from)
    })
}

/// A running monitor; `generation` filters out updates from replaced ones.
struct Running {
    server: Server,
    generation: u64,
    /// The "Retry" count it was started with.
    attempt: u64,
    _monitor: Monitor,
}

#[derive(Default)]
struct Counters {
    generation: u64,
    interval: Option<Duration>,
}

type Updates = tokio::sync::mpsc::UnboundedSender<(String, u64, Update)>;
type Inbox = tokio::sync::mpsc::UnboundedReceiver<(String, u64, Update)>;

/// Called once by the root: provides `Fleet` and runs the monitors.
pub fn use_fleet(session: Session, settings: Signal<Settings>) -> Fleet {
    let mut load_error = use_signal(|| None::<Message>);
    let mut servers = use_signal(Vec::<Server>::new);
    // The list is sealed: it is read after unlock and dropped on lock, so
    // addresses are not in memory while the app is locked.
    use_effect(move || {
        let loaded = match session.read().as_ref() {
            None => Ok(Vec::new()),
            Some(key) => ServerStore::default_location(key)
                .ok_or(Message::from(Text::NoDataFolder))
                .and_then(|store| store.load().map_err(Message::from)),
        };
        match loaded {
            Ok(list) => {
                load_error.set(None);
                servers.set(list);
            }
            Err(message) => {
                load_error.set(Some(message));
                servers.set(Vec::new());
            }
        }
    });
    let mut metrics = use_signal(HashMap::<String, ServerMetrics>::new);
    let retries = use_signal(HashMap::<String, u64>::new);
    let fleet = use_context_provider(|| Fleet {
        servers,
        load_error,
        metrics,
        retries,
    });
    let running = use_hook(|| Rc::new(RefCell::new(HashMap::<String, Running>::new())));
    // Kept outside the effect's closure: the root re-creates that closure on
    // every render, so locals there would reset and restart every monitor.
    let counters = use_hook(|| Rc::new(RefCell::new(Counters::default())));
    let (updates, inbox) = use_hook(|| {
        let (sender, receiver) = tokio::sync::mpsc::unbounded_channel();
        (sender, Rc::new(RefCell::new(Some::<Inbox>(receiver))))
    });

    // Updates arrive from monitor threads; stale generations are dropped.
    use_future({
        let running = running.clone();
        move || {
            let running = running.clone();
            let inbox = inbox.borrow_mut().take();
            async move {
                let Some(mut inbox) = inbox else {
                    return;
                };
                while let Some((id, generation, update)) = inbox.recv().await {
                    let current = running.borrow().get(&id).map(|r| r.generation);
                    if current == Some(generation)
                        && let Some(entry) = metrics.write().get_mut(&id)
                    {
                        entry.apply(update);
                    }
                }
            }
        }
    });

    // One monitor per server with a key while unlocked. A new interval
    // restarts all of them; new connection settings restart that one.
    use_effect({
        let running = running.clone();
        let updates: Updates = updates.clone();
        move || {
            let mut counters = counters.borrow_mut();
            let list = servers.read().clone();
            let interval = settings.read().poll_interval();
            let attempts = retries.read().clone();
            let attempt = |id: &str| attempts.get(id).copied().unwrap_or(0);
            let mut running = running.borrow_mut();
            let mut board = metrics.write();
            let Some(session_key) = session.read().clone() else {
                running.clear();
                board.clear();
                return;
            };
            if counters.interval != Some(interval) {
                counters.interval = Some(interval);
                running.clear();
            }
            running.retain(|id, entry| {
                entry.attempt == attempt(id)
                    && list.iter().any(|s| {
                        &s.id == id && connection_fields(s) == connection_fields(&entry.server)
                    })
            });
            board.retain(|id, _| running.contains_key(id));
            for server in &list {
                let Some(key_id) = server.key_id.clone() else {
                    continue;
                };
                if let Some(entry) = running.get_mut(&server.id) {
                    // Same connection, maybe a new name: keep the monitor.
                    entry.server = server.clone();
                    continue;
                }
                counters.generation += 1;
                let generation = counters.generation;
                let sender = updates.clone();
                let id = server.id.clone();
                let report: Report = Box::new(move |update| {
                    let _ = sender.send((id.clone(), generation, update));
                });
                let monitor = Monitor::start(
                    server.clone(),
                    key_source(session_key.clone(), key_id),
                    interval,
                    report,
                );
                board.insert(server.id.clone(), ServerMetrics::new(interval));
                running.insert(
                    server.id.clone(),
                    Running {
                        server: server.clone(),
                        generation,
                        attempt: attempt(&server.id),
                        _monitor: monitor,
                    },
                );
            }
        }
    });

    fleet
}
