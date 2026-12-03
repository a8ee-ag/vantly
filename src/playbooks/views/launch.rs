//! Before a run: which servers, check run or real, the declared secrets,
//! the production confirmation, then Touch ID.

use super::page::Shelf;
use crate::{
    desktop::Session,
    i18n::{Message, Text, use_language},
    playbooks::runs::Runs,
    servers::{Server, fleet::Fleet},
};
use dioxus::prelude::*;
use std::collections::HashSet;
use vantly_core::ansible::{Job, find_ansible, preselect, secret_asks};
use vantly_platform::{Keychain, blocking, confirm_user};
use vantly_secrets::Keyring;
use zeroize::Zeroizing;

/// Why a server cannot take part, if it cannot.
fn unusable(server: &Server) -> Option<Text> {
    if server.key_id.is_none() {
        Some(Text::IssueNoKey)
    } else if server.host_key.is_none() {
        Some(Text::RunNeedsPin)
    } else {
        None
    }
}

#[component]
pub(super) fn Launch(
    id: String,
    on_cancel: EventHandler<()>,
    on_started: EventHandler<u64>,
) -> Element {
    let t = use_language();
    let shelf: Shelf = use_context();
    let fleet: Fleet = use_context();
    let runs: Runs = use_context();
    let session: Session = use_context();
    let Some(playbook) = shelf.list.peek().iter().find(|p| p.id == id).cloned() else {
        return rsx! {};
    };
    let servers: Vec<Server> = fleet.servers.read().clone();
    let asks = secret_asks(&playbook.text);
    let mut chosen = use_signal({
        let (servers, text) = (servers.clone(), playbook.text.clone());
        move || -> HashSet<String> {
            let usable: Vec<Server> = servers
                .iter()
                .filter(|s| unusable(s).is_none())
                .cloned()
                .collect();
            preselect(&text, &usable).into_iter().collect()
        }
    });
    let mut check = use_signal(|| true);
    let mut secrets = use_signal({
        let count = asks.len();
        move || vec![Zeroizing::new(String::new()); count]
    });
    let mut typed = use_signal(String::new);
    let mut error = use_signal(|| None::<Message>);
    let mut busy = use_signal(|| false);
    let installer: crate::playbooks::installer::Installer = use_context();
    let picked: Vec<Server> = servers
        .iter()
        .filter(|s| chosen.read().contains(&s.id))
        .cloned()
        .collect();
    let production = picked.iter().any(|s| s.production);
    let must_type = production && !*check.read();

    let start = {
        let (playbook, picked, asks) = (playbook.clone(), picked.clone(), asks.clone());
        move |event: FormEvent| {
            event.prevent_default();
            if *busy.peek() {
                return;
            }
            if picked.is_empty() {
                return error.set(Some(Text::AnsibleNoTargets.into()));
            }
            if secrets.peek().iter().any(|s| s.is_empty()) {
                return error.set(Some(Text::RunSecretEmpty.into()));
            }
            if must_type && *typed.peek() != playbook.name {
                return error.set(Some(
                    Message::from(Text::TypeToConfirm).with("name", playbook.name.as_str()),
                ));
            }
            if installer.busy() {
                return error.set(Some(Text::InstallBusy.into()));
            }
            let Some(ansible) = find_ansible() else {
                return error.set(Some(Text::AnsibleNotFound.into()));
            };
            let Some(key) = session.peek().clone() else {
                return;
            };
            let values: Vec<(String, Zeroizing<String>)> = asks
                .iter()
                .map(|a| a.name.clone())
                .zip(secrets.peek().iter().cloned())
                .collect();
            let (playbook, picked, check) = (playbook.clone(), picked.clone(), *check.peek());
            let reason = t.text(Text::RunReason).to_owned();
            busy.set(true);
            error.set(None);
            spawn(async move {
                let prepared = blocking(move || {
                    confirm_user(&reason).map_err(|e| Message::from(&e))?;
                    let keyring = Keyring::new(&Keychain);
                    let mut targets = Vec::new();
                    for server in &picked {
                        let key_id = server.key_id.clone().unwrap_or_default();
                        let signer = keyring.signer(&key, &key_id).map_err(Message::from)?;
                        targets.push((server.clone(), signer));
                    }
                    Ok::<_, Message>((targets, picked))
                })
                .await;
                busy.set(false);
                match prepared {
                    Some(Ok((targets, picked))) => {
                        let job = Job {
                            ansible,
                            playbook: playbook.text.clone(),
                            targets,
                            check,
                            secrets: values,
                        };
                        on_started.call(runs.start(playbook.name.clone(), &picked, job));
                    }
                    Some(Err(message)) => error.set(Some(message)),
                    None => error.set(Some(Text::OperationInterrupted.into())),
                }
            });
        }
    };

    rsx! {
        div { class: "overlay",
            form { class: if must_type { "dialog wide alarm" } else { "dialog wide" }, onsubmit: start,
                h3 { {t.render(&Message::from(Text::RunTitle).with("name", playbook.name.as_str()))} }
                p { class: "muted small", {t.text(Text::RunServersHint)} }
                div { class: "run-servers",
                    if servers.is_empty() {
                        p { class: "muted small", {t.text(Text::ServersEmpty)} }
                    }
                    for server in servers.iter().cloned() {
                        label { key: "{server.id}", class: "check",
                            input {
                                r#type: "checkbox",
                                disabled: unusable(&server).is_some(),
                                checked: chosen.read().contains(&server.id),
                                onchange: { let id = server.id.clone(); move |e: FormEvent| { if e.checked() { chosen.write().insert(id.clone()); } else { chosen.write().remove(&id); } } },
                            }
                            span { "{server.name}" }
                            if server.production {
                                span { class: "badge prod", {t.text(Text::ProdBadge)} }
                            }
                            for group in server.groups.iter() {
                                span { class: "badge", "{group}" }
                            }
                            if let Some(why) = unusable(&server) {
                                span { class: "muted small", {t.text(why)} }
                            }
                        }
                    }
                }
                label { class: "check",
                    input { r#type: "checkbox", checked: *check.read(), onchange: move |e| check.set(e.checked()) }
                    {t.text(Text::RunCheckMode)}
                }
                if !*check.read() {
                    p { class: "warning small", {t.text(Text::RunRealWarning)} }
                }
                for (index, ask) in asks.iter().enumerate() {
                    label { key: "{ask.name}",
                        if ask.label.is_empty() { "{ask.name}" } else { "{ask.label} ({ask.name})" }
                        input { r#type: "password", autocomplete: "off", oninput: move |e| secrets.write()[index] = Zeroizing::new(e.value()) }
                    }
                }
                if must_type {
                    label {
                        {t.render(&Message::from(Text::TypeToConfirm).with("name", playbook.name.as_str()))}
                        input { value: "{typed}", oninput: move |e| typed.set(e.value()) }
                    }
                }
                if let Some(message) = error.read().as_ref() {
                    p { class: "error", role: "alert", {t.render(message)} }
                }
                div { class: "dialog-actions",
                    button { r#type: "button", disabled: *busy.read(), onclick: move |_| on_cancel.call(()), {t.text(Text::Cancel)} }
                    button {
                        class: if *check.read() { "primary" } else { "danger" },
                        r#type: "submit",
                        disabled: *busy.read() || picked.is_empty(),
                        if *busy.read() { {t.text(Text::WaitingConfirmation)} } else if *check.read() { {t.text(Text::RunStartCheck)} } else { {t.text(Text::RunStartReal)} }
                    }
                }
            }
        }
    }
}
