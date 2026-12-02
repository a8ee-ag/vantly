//! One listener tab: its state and warnings, the controls, the byte window
//! and the reply line.

use super::{reply::Reply, window::ByteWindow};
use crate::{
    i18n::{Message, Text, use_language},
    listener::{
        Command, Exposure, Reach,
        manager::{Listeners, Place, Status},
    },
};
use dioxus::prelude::*;

#[component]
pub(super) fn TabView(id: u64) -> Element {
    let t = use_language();
    let listeners: Listeners = use_context();
    let tabs = listeners.tabs.read();
    let Some(tab) = tabs.iter().find(|tab| tab.id == id) else {
        return rsx! {};
    };
    let on_server = matches!(tab.place, Place::Server(_));
    let wide = tab.options.reach == Reach::Everywhere;
    let running = matches!(tab.status, Status::Starting | Status::Open(..));
    let connected = tab.client.is_some();
    let (class, state) = match (&tab.status, &tab.client) {
        (Status::Starting, _) => ("muted", t.text(Text::ListenerStarting).to_owned()),
        (Status::Open(address, _), None) => (
            "live",
            t.render(&Message::from(Text::ListenerOpen).with("address", address.to_string())),
        ),
        (Status::Open(address, _), Some(peer)) => (
            "live",
            t.render(
                &Message::from(Text::ListenerTalking)
                    .with("address", address.to_string())
                    .with("peer", peer.to_string()),
            ),
        ),
        (Status::Stopped(None), _) => ("muted", t.text(Text::ListenerStopped).to_owned()),
        (Status::Stopped(Some(message)), _) => ("error", t.render(message)),
    };
    let exposure = tab.exposure;
    // The byte window reads the tab itself; the guard is dropped before it renders.
    drop(tabs);

    rsx! {
        div { class: "listener-state",
            span { class: "small {class}", role: "status", "{state}" }
            div { class: "server-actions",
                if connected {
                    button { onclick: move |_| listeners.send(id, Command::Close), {t.text(Text::ListenerKick)} }
                }
                if running {
                    button { class: "danger", onclick: move |_| listeners.stop(id), {t.text(Text::ListenerStop)} }
                } else {
                    button { class: "primary", onclick: move |_| listeners.start(id), {t.text(Text::ListenerRestart)} }
                }
            }
        }
        if wide && running && !on_server {
            p { class: "warning small", {t.text(Text::ListenerOpenWarning)} }
        }
        if on_server && wide && exposure == Some(Exposure::LoopbackOnly) {
            p { class: "warning small", {t.text(Text::ListenerLoopbackOnly)} }
            pre { class: "public-key", "GatewayPorts clientspecified" }
        }
        if on_server && wide && exposure == Some(Exposure::Everywhere) {
            p { class: "muted small", {t.text(Text::ListenerFirewallNote)} }
        }
        ByteWindow { id }
        Reply { id, connected }
    }
}
