//! The list of playbooks with import, export and delete.

use super::{files::Transfer, page::Shelf};
use crate::{
    i18n::{Message, Text, use_language},
    playbooks::Playbook,
    playbooks::runs::{RunState, Runs},
};
use dioxus::prelude::*;
use vantly_core::{ansible::secret_asks, listener::utc_seconds};

#[component]
pub(super) fn PlaybookList(
    on_open: EventHandler<Option<String>>,
    on_launch: EventHandler<String>,
    on_run: EventHandler<u64>,
) -> Element {
    let t = use_language();
    let shelf: Shelf = use_context();
    let runs: Runs = use_context();
    let mut deleting = use_signal(|| None::<Playbook>);
    let notice = use_signal(|| None::<(bool, Message)>);
    let writable = shelf.load_error.read().is_none();
    let list = shelf.list.read().clone();
    let recent: Vec<(u64, String, bool, Option<bool>)> = runs
        .list
        .read()
        .iter()
        .rev()
        .map(|r| {
            let outcome = match &r.state {
                RunState::Finished(Ok(0)) => Some(true),
                RunState::Finished(_) => Some(false),
                _ => None,
            };
            (r.id, r.playbook.clone(), r.check, outcome)
        })
        .collect();

    rsx! {
        section { class: "servers playbooks",
            div { class: "section-head",
                p { class: "muted small", {t.text(Text::PlaybooksIntro)} }
                div { class: "server-actions",
                    Transfer { notice, writable }
                    button { class: "primary", disabled: !writable, onclick: move |_| on_open.call(None), {t.text(Text::PlaybookNew)} }
                }
            }
            if let Some(error) = shelf.load_error.read().as_ref() {
                p { class: "error", role: "alert", {t.render(error)} }
            }
            if let Some((ok, message)) = notice.read().as_ref() {
                p { class: if *ok { "notice small" } else { "error small" }, role: "status", {t.render(message)} }
            }
            if list.is_empty() && writable {
                p { class: "empty", {t.text(Text::PlaybooksEmpty)} }
            }
            if !recent.is_empty() {
                div { class: "recent-runs",
                    span { class: "muted small", {t.text(Text::RunsThisSession)} }
                    for (id, name, check, outcome) in recent {
                        button {
                            key: "{id}",
                            class: match outcome { Some(true) => "run-chip ok", Some(false) => "run-chip failed", None => "run-chip live" },
                            onclick: move |_| on_run.call(id),
                            match outcome { Some(true) => "✓ ", Some(false) => "✗ ", None => "⏳ " }
                            "{name}"
                            if check { span { class: "muted", " · " {t.text(Text::RunCheckBadge)} } }
                        }
                    }
                }
            }
            ul { class: "server-list",
                for playbook in list {
                    li { key: "{playbook.id}", class: "server",
                        div { class: "server-main", onclick: { let id = playbook.id.clone(); move |_| on_open.call(Some(id.clone())) },
                            span { class: "server-name", "{playbook.name}" }
                            if playbook.updated > 0 {
                                span { class: "muted small", {utc_seconds(playbook.updated as i64)} }
                            }
                            for ask in secret_asks(&playbook.text) {
                                span { class: "badge", title: "{ask.label}", "🔑 {ask.name}" }
                            }
                        }
                        div { class: "server-actions",
                            button { class: "primary", onclick: { let id = playbook.id.clone(); move |_| on_launch.call(id.clone()) }, {t.text(Text::RunButton)} }
                            button { onclick: { let id = playbook.id.clone(); move |_| on_open.call(Some(id.clone())) }, {t.text(Text::Edit)} }
                            button {
                                class: "danger",
                                disabled: !writable,
                                onclick: { let playbook = playbook.clone(); move |_| deleting.set(Some(playbook.clone())) },
                                {t.text(Text::Delete)}
                            }
                        }
                    }
                }
            }
        }
        if let Some(target) = deleting.read().clone() {
            div { class: "overlay",
                div { class: "dialog",
                    h3 { {t.render(&Message::from(Text::PlaybookDeleteTitle).with("name", target.name.as_str()))} }
                    p { {t.text(Text::PlaybookDeleteBody)} }
                    div { class: "dialog-actions",
                        button { onclick: move |_| deleting.set(None), {t.text(Text::Cancel)} }
                        button {
                            class: "danger",
                            onclick: move |_| {
                                let next: Vec<Playbook> = shelf.list.peek().iter().filter(|p| p.id != target.id).cloned().collect();
                                let mut notice = notice;
                                if let Err(message) = shelf.save(next) {
                                    notice.set(Some((false, message)));
                                }
                                deleting.set(None);
                            },
                            {t.text(Text::Delete)}
                        }
                    }
                }
            }
        }
    }
}
