//! Saved rules and their tunnels for the whole app, like `servers::fleet`:
//! rules run in any section while the app is unlocked.

use super::{Report, Rule, RuleState, Tunnel, check_rules, rules_file};
use crate::{
    desktop::Session,
    i18n::{Message, Text},
    servers::{
        Server,
        fleet::{Fleet, key_source},
    },
};
use dioxus::prelude::*;
use std::{
    cell::RefCell,
    collections::{HashMap, HashSet},
    rc::Rc,
};

/// Shared through context; every field is a signal.
#[derive(Clone, Copy)]
pub struct Forwards {
    pub rules: Signal<Vec<Rule>>,
    /// Set when `forwards.json` cannot be read: saving stays off.
    pub load_error: Signal<Option<Message>>,
    /// Rules switched on in this session.
    pub active: Signal<HashSet<String>>,
    pub states: Signal<HashMap<String, RuleState>>,
}

struct Running {
    server: Server,
    rules: Vec<Rule>,
    generation: u64,
    _tunnel: Tunnel,
}

/// Outside the effect's closure: the root re-creates it on every render.
struct Counters {
    generation: u64,
    /// True while locked; the next unlock switches on autostart rules.
    locked: bool,
}

type Update = (String, u64, String, RuleState);

/// Fields that define the connection; renaming a server or marking it
/// "prod" keeps its tunnels (the same idea as in `servers::fleet`).
fn connection_fields(server: &Server) -> impl PartialEq + use<'_> {
    (
        &server.id,
        &server.host,
        server.port,
        &server.user,
        &server.key_id,
        &server.host_key,
    )
}

/// Called once by the root, after `use_fleet`.
pub fn use_forwards(session: Session) -> Forwards {
    let fleet: Fleet = use_context();
    let mut load_error = use_signal(|| None::<Message>);
    let mut rules = use_signal(Vec::<Rule>::new);
    // Rules are sealed: read after unlock, dropped on lock. Until they are
    // read, autostart waits (it needs this session's list).
    let mut loaded = use_signal(|| false);
    use_effect(move || {
        let Some(key) = session.read().clone() else {
            rules.set(Vec::new());
            loaded.set(false);
            return;
        };
        match rules_file(&key)
            .ok_or(Message::from(Text::NoDataFolder))
            .and_then(|file| file.load::<Rule>().map_err(Message::from))
        {
            Ok(list) => {
                load_error.set(None);
                rules.set(list);
            }
            Err(message) => {
                load_error.set(Some(message));
                rules.set(Vec::new());
            }
        }
        loaded.set(true);
    });
    let mut active = use_signal(HashSet::<String>::new);
    let mut states = use_signal(HashMap::<String, RuleState>::new);
    let forwards = use_context_provider(|| Forwards {
        rules,
        load_error,
        active,
        states,
    });
    let running = use_hook(|| Rc::new(RefCell::new(HashMap::<String, Running>::new())));
    let counters = use_hook(|| {
        Rc::new(RefCell::new(Counters {
            generation: 0,
            locked: true,
        }))
    });
    let (sender, inbox) = use_hook(|| {
        let (sender, receiver) = tokio::sync::mpsc::unbounded_channel::<Update>();
        (sender, Rc::new(RefCell::new(Some(receiver))))
    });

    // States from tunnel threads; replaced tunnels are ignored.
    use_future({
        let running = running.clone();
        move || {
            let running = running.clone();
            let inbox = inbox.borrow_mut().take();
            async move {
                let Some(mut inbox) = inbox else {
                    return;
                };
                while let Some((server_id, generation, rule_id, state)) = inbox.recv().await {
                    let current = running.borrow().get(&server_id).map(|r| r.generation);
                    if current == Some(generation) {
                        states.write().insert(rule_id, state);
                    }
                }
            }
        }
    });

    // One tunnel per server with switched-on rules; any change to that
    // server or its rules restarts its tunnel, others keep running.
    use_effect({
        let running = running.clone();
        move || {
            // Bad rules from the file never start; the screen shows why.
            let (all, _) = check_rules(&rules.read());
            let servers = fleet.servers.read().clone();
            let mut counters = counters.borrow_mut();
            let mut running = running.borrow_mut();
            let Some(session_key) = session.read().clone() else {
                running.clear();
                states.write().clear();
                counters.locked = true;
                return;
            };
            if !*loaded.read() {
                return;
            }
            if counters.locked {
                counters.locked = false;
                active.set(
                    all.iter()
                        .filter(|r| r.autostart)
                        .map(|r| r.id.clone())
                        .collect(),
                );
            }
            let on = active.read().clone();
            let mut wanted = HashMap::<String, Vec<Rule>>::new();
            for rule in all.iter().filter(|r| on.contains(&r.id)) {
                wanted
                    .entry(rule.server_id.clone())
                    .or_default()
                    .push(rule.clone());
            }
            running.retain(|server_id, entry| {
                wanted.get(server_id) == Some(&entry.rules)
                    && servers
                        .iter()
                        .any(|s| connection_fields(s) == connection_fields(&entry.server))
            });
            let mut board = states.write();
            board.retain(|id, _| on.contains(id));
            for (server_id, list) in wanted {
                if running.contains_key(&server_id) {
                    continue;
                }
                let server = servers.iter().find(|s| s.id == server_id);
                let Some((server, key_id)) =
                    server.and_then(|s| s.key_id.clone().map(|k| (s.clone(), k)))
                else {
                    let message: Message = if server.is_some() {
                        Text::SshNoKey.into()
                    } else {
                        Text::ServerDeleted.into()
                    };
                    for rule in &list {
                        board.insert(rule.id.clone(), RuleState::Failed(message.clone()));
                    }
                    continue;
                };
                counters.generation += 1;
                let generation = counters.generation;
                let sender = sender.clone();
                let id = server_id.clone();
                let report: Report = std::sync::Arc::new(move |rule_id: &str, state| {
                    let _ = sender.send((id.clone(), generation, rule_id.to_owned(), state));
                });
                for rule in &list {
                    board.insert(rule.id.clone(), RuleState::Connecting);
                }
                let tunnel = Tunnel::start(
                    server.clone(),
                    key_source(session_key.clone(), key_id),
                    list.clone(),
                    report,
                );
                running.insert(
                    server_id,
                    Running {
                        server,
                        rules: list,
                        generation,
                        _tunnel: tunnel,
                    },
                );
            }
        }
    });

    forwards
}

#[cfg(test)]
#[path = "tests/manager.rs"]
mod tests;
