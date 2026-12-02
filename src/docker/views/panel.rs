use super::{
    confirm::ConfirmDialog,
    pending::Pending,
    remote::on_server,
    rows::{ContainerRow, GroupBlock},
};
use crate::{
    desktop::Session,
    docker::{DockerError, Request, Snapshot, apply, confirmation, fetch},
    i18n::{Message, Text, use_language},
    servers::Server,
    ssh,
};
use dioxus::prelude::*;

#[derive(Clone, PartialEq)]
enum Listing {
    Loading,
    Ready(Snapshot),
    Failed(Message),
}

#[component]
pub fn DockerPanel(server: Server) -> Element {
    let t = use_language();
    let session: Session = use_context();
    let listing = use_signal(|| Listing::Loading);
    // Bumped by every load; only the latest load may show its answer, even
    // when an older, slower one finishes after it.
    let loads = use_signal(|| 0u64);
    let mut pending = use_signal(|| None::<Pending>);
    let mut done = use_signal(|| None::<Message>);

    let reload = {
        let server = server.clone();
        move || {
            // Signals are Copy; local copies keep this closure `Fn`.
            let (mut listing, mut loads) = (listing, loads);
            listing.set(Listing::Loading);
            let load = *loads.peek() + 1;
            loads.set(load);
            let server = server.clone();
            spawn(async move {
                let result = on_server(session, server, |server, key| {
                    ssh::try_block_on(fetch(server, key))
                        .map_err(DockerError::Ssh)
                        .and_then(|result| result)
                })
                .await;
                if *loads.peek() != load {
                    return;
                }
                listing.set(match result {
                    Ok(snapshot) => Listing::Ready(snapshot),
                    Err(message) => Listing::Failed(message),
                });
            });
        }
    };

    // Loads once per server page; "Refresh" and finished actions reload.
    use_hook({
        let reload = reload.clone();
        move || reload()
    });

    let confirm = {
        let server = server.clone();
        let reload = reload.clone();
        move |_| {
            // Enter submits the form even while the button is disabled: an
            // action already on its way must not be sent a second time.
            let Some(current) = pending.read().clone().filter(|p| !p.running) else {
                return;
            };
            let request = match current.resolved() {
                Ok(request) => request,
                Err(message) => {
                    if let Some(p) = pending.write().as_mut() {
                        p.error = Some(message);
                    }
                    return;
                }
            };
            if !confirmation(&request, server.production).accepts(&current.typed) {
                return;
            }
            if let Some(p) = pending.write().as_mut() {
                p.running = true;
                p.error = None;
            }
            let server = server.clone();
            let reload = reload.clone();
            spawn(async move {
                let done_message = Message::from(Text::DockerDone)
                    .with("action", request.action.label())
                    .with("target", request.label.as_str());
                let target = request.clone();
                let result = on_server(session, server, move |server, key| {
                    ssh::try_block_on(apply(server, key, &target))
                        .map_err(DockerError::Ssh)
                        .and_then(|result| result)
                })
                .await;
                match result {
                    Ok(()) => {
                        pending.set(None);
                        done.set(Some(done_message));
                        reload();
                    }
                    Err(message) => {
                        if let Some(p) = pending.write().as_mut() {
                            p.running = false;
                            p.error = Some(message);
                        }
                        // A failed or unfinished action may still have changed
                        // something: show the server's real state.
                        reload();
                    }
                }
            });
        }
    };

    // Captures only signals, so it is `Copy` and can be handed to every row.
    let open = move |request: Request| {
        done.set(None);
        pending.set(Some(Pending::new(request)));
    };

    rsx! {
        section { class: "servers detail docker",
            div { class: "section-head",
                h2 { "Docker" }
                button {
                    disabled: *listing.read() == Listing::Loading,
                    onclick: {
                        let reload = reload.clone();
                        move |_| {
                            done.set(None);
                            reload()
                        }
                    },
                    {t.text(Text::Refresh)}
                }
            }
            if let Some(message) = done.read().as_ref() {
                p { class: "small live", role: "status", {t.render(message)} }
            }
            match listing.read().clone() {
                Listing::Loading => rsx! { p { class: "muted", {t.text(Text::DockerLoading)} } },
                Listing::Failed(message) => rsx! { p { class: "error", role: "alert", {t.render(&message)} } },
                Listing::Ready(snapshot) if snapshot.is_empty() => rsx! {
                    p { class: "muted", {t.text(Text::DockerEmpty)} }
                },
                Listing::Ready(snapshot) => rsx! {
                    for group in snapshot.groups.iter().cloned() {
                        GroupBlock {
                            key: "{group.name}",
                            group,
                            on_action: open,
                        }
                    }
                    if !snapshot.single.is_empty() {
                        div { class: "docker-group",
                            div { class: "docker-group-head",
                                span { class: "card-title", {t.text(Text::DockerSingle)} }
                                span { class: "muted small", {t.text(Text::DockerSingleHint)} }
                            }
                            ul { class: "containers",
                                for container in snapshot.single.iter().cloned() {
                                    ContainerRow {
                                        key: "{container.id}",
                                        container,
                                        on_action: open,
                                    }
                                }
                            }
                        }
                    }
                },
            }
        }

        if let Some(current) = pending.read().clone() {
            ConfirmDialog {
                pending: current,
                production: server.production,
                on_typed: move |text| {
                    if let Some(p) = pending.write().as_mut() {
                        p.typed = text;
                    }
                },
                on_replicas: move |text| {
                    if let Some(p) = pending.write().as_mut() {
                        p.replicas = text;
                        p.error = None;
                    }
                },
                on_cancel: move |_| pending.set(None),
                on_confirm: confirm.clone(),
            }
        }
    }
}
