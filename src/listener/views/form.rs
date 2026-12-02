//! The form for a new listener: where, who may connect, port, `-k`.

use crate::{
    i18n::{Message, Text, use_language},
    listener::{Options, Reach, manager::Place},
    servers::{Server, fleet::Fleet},
};
use dioxus::prelude::*;

/// The select's value for "this Mac"; server ids never contain `:`.
const MAC: &str = ":mac";

#[component]
pub(super) fn NewListener(
    can_cancel: bool,
    on_open: EventHandler<(Place, Options)>,
    on_cancel: EventHandler<()>,
) -> Element {
    let t = use_language();
    let fleet: Fleet = use_context();
    // Only servers that can sign in can listen.
    let servers: Vec<Server> = fleet
        .servers
        .read()
        .iter()
        .filter(|s| s.key_id.is_some())
        .cloned()
        .collect();
    let mut place = use_signal(|| MAC.to_owned());
    let mut reach = use_signal(|| Reach::Loopback);
    let mut port = use_signal(String::new);
    let mut keep = use_signal(|| false);
    let mut error = use_signal(|| None::<Message>);
    let on_server = place.read().as_str() != MAC;

    let submit = {
        let servers = servers.clone();
        move |event: FormEvent| {
            event.prevent_default();
            let Some(number) = port.peek().trim().parse::<u16>().ok().filter(|p| *p > 0) else {
                error.set(Some(Text::ListenerBadPort.into()));
                return;
            };
            let chosen = place.peek().clone();
            let target = if chosen == MAC {
                Place::Mac
            } else {
                match servers.iter().find(|s| s.id == chosen) {
                    Some(server) => Place::Server(server.clone()),
                    None => {
                        error.set(Some(Text::ServerGone.into()));
                        return;
                    }
                }
            };
            on_open.call((
                target,
                Options {
                    reach: *reach.peek(),
                    port: number,
                    keep: *keep.peek(),
                },
            ));
        }
    };

    rsx! {
        form { class: "dialog listener-form", onsubmit: submit,
            h3 { {t.text(Text::ListenerNew)} }
            label { {t.text(Text::ListenerWhere)}
                select {
                    onchange: move |e| place.set(e.value()),
                    option { value: MAC, selected: !on_server, {t.text(Text::ListenerOnMac)} }
                    for server in servers.iter() {
                        option {
                            key: "{server.id}",
                            value: "{server.id}",
                            selected: *place.read() == server.id,
                            "{server.name}"
                        }
                    }
                }
            }
            div { class: "kind-choice",
                for (choice, label) in [
                    (Reach::Loopback, t.text(Text::ListenerReachLoopback)),
                    (Reach::Everywhere, t.text(Text::ListenerReachEverywhere)),
                ] {
                    label { class: if *reach.read() == choice { "check kind active" } else { "check kind" },
                        input {
                            r#type: "radio",
                            name: "reach",
                            checked: *reach.read() == choice,
                            onchange: move |_| reach.set(choice),
                        }
                        "{label}"
                    }
                }
            }
            if *reach.read() == Reach::Everywhere {
                p { class: "warning small",
                    if on_server { {t.text(Text::ListenerServerOpenWarning)} } else { {t.text(Text::ListenerOpenWarning)} }
                }
            }
            label { class: "port", {t.text(Text::Port)}
                input {
                    value: "{port}",
                    inputmode: "numeric",
                    placeholder: "9000",
                    autofocus: true,
                    oninput: move |e| {
                        port.set(e.value());
                        error.set(None);
                    },
                }
            }
            label { class: "check",
                input {
                    r#type: "checkbox",
                    checked: *keep.read(),
                    onchange: move |e| keep.set(e.checked()),
                }
                {t.text(Text::ListenerKeep)}
            }
            if let Some(message) = error.read().as_ref() {
                p { class: "error", role: "alert", {t.render(message)} }
            }
            div { class: "dialog-actions",
                if can_cancel {
                    button { r#type: "button", onclick: move |_| on_cancel.call(()), {t.text(Text::Cancel)} }
                }
                button { class: "primary", r#type: "submit", {t.text(Text::ListenerStart)} }
            }
        }
    }
}
