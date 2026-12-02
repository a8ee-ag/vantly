//! One server's page: its metrics and, when it has a key, its Docker block.

use super::{
    OpenServer,
    probe::{ProbeState, run_probe},
};
use crate::{
    desktop::Session, docker::views::DockerPanel, metrics::views::ServerDetail, servers::Server,
    servers::fleet::Fleet, terminal::views::Terminals,
};
use dioxus::prelude::*;

#[component]
pub(super) fn ServerPage(server: Server, probe: Signal<Option<ProbeState>>) -> Element {
    let session: Session = use_context();
    let fleet: Fleet = use_context();
    let OpenServer(mut selected) = use_context();
    let mut terminals: Terminals = use_context();
    rsx! {
        ServerDetail {
            metrics: fleet.metrics.read().get(&server.id).cloned(),
            on_back: move |_| selected.set(None),
            on_check: {
                let server = server.clone();
                move |_| run_probe(session, probe, server.clone())
            },
            on_terminal: {
                let server = server.clone();
                move |_| terminals.write().open(server.clone())
            },
            server: server.clone(),
        }
        // Keyed by server: switching servers loads a fresh list.
        if server.key_id.is_some() {
            DockerPanel { key: "{server.id}", server }
        }
    }
}
