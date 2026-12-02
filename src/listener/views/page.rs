use super::{form::NewListener, tab::TabView};
use crate::{
    i18n::{Language, Text, use_language},
    listener::manager::{Listeners, Place, Tab},
};
use dioxus::prelude::*;

/// "Mac :9000", "web-1 :8080".
pub(super) fn title(t: Language, tab: &Tab) -> String {
    let place = match &tab.place {
        Place::Mac => t.text(Text::ListenerOnMac).to_owned(),
        Place::Server(server) => server.name.clone(),
    };
    format!("{place} :{}", tab.options.port)
}

#[component]
pub fn ListenerPage() -> Element {
    let t = use_language();
    let listeners: Listeners = use_context();
    let mut adding = use_signal(|| false);
    let active = *listeners.active.read();
    // Only what the tab bar needs: the conversations stay where they are.
    let heads: Vec<(u64, String, bool, bool)> = listeners
        .tabs
        .read()
        .iter()
        .map(|tab| {
            let production = matches!(&tab.place, Place::Server(s) if s.production);
            (tab.id, title(t, tab), tab.unread, production)
        })
        .collect();
    let empty = heads.is_empty();

    rsx! {
        section { class: "servers listener",
            p { class: "muted small", {t.text(Text::ListenerIntro)} }
            div { class: "listener-tabs",
                for (id, name, unread, production) in heads {
                    div {
                        key: "{id}",
                        class: if active == Some(id) && !*adding.read() { "listener-tab active" } else { "listener-tab" },
                        onclick: move |_| {
                            adding.set(false);
                            listeners.activate(id);
                        },
                        if unread {
                            span { class: "unread", title: t.text(Text::ListenerUnread) }
                        }
                        if production {
                            span { class: "badge prod", {t.text(Text::ProdBadge)} }
                        }
                        span { "{name}" }
                        button {
                            class: "terminal-close",
                            title: t.text(Text::ListenerCloseTab),
                            onclick: move |event: MouseEvent| {
                                event.stop_propagation();
                                listeners.close(id);
                            },
                            "×"
                        }
                    }
                }
                button {
                    class: if *adding.read() || empty { "icon-button active" } else { "icon-button" },
                    title: t.text(Text::ListenerNew),
                    onclick: move |_| adding.set(true),
                    "+"
                }
            }
            if *adding.read() || empty {
                NewListener {
                    can_cancel: !empty,
                    on_open: move |(place, options)| {
                        adding.set(false);
                        listeners.open(place, options);
                    },
                    on_cancel: move |_| adding.set(false),
                }
            } else if let Some(id) = active {
                TabView { key: "{id}", id }
            }
        }
    }
}
