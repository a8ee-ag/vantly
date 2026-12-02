//! The managing list: search, order, add, edit, delete; a click opens the
//! server page. Live metrics come from `fleet`, which watches servers for the
//! whole app.

use super::{
    OpenServer,
    drag::drag_script,
    form::{Editing, ServerForm},
    matches_search,
    page::ServerPage,
    probe::{ProbeDialog, ProbeState, run_probe},
    row::{DeleteDialog, ServerRow},
};
use crate::{
    desktop::Session,
    i18n::{Message, Text, use_language},
    keys::{KeyEntry, library_file},
    servers::{Server, ServerDraft, ServerStore, apply_order, fleet::Fleet, new_id},
};
use dioxus::prelude::*;

/// The managing list: search, order, add, edit, delete; a click opens the page.
#[component]
pub fn ServerList() -> Element {
    let t = use_language();
    let session: Session = use_context();
    let store = use_hook(|| {
        session
            .peek()
            .as_ref()
            .and_then(ServerStore::default_location)
            .map(std::rc::Rc::new)
    });
    let Fleet {
        servers,
        load_error,
        metrics,
        ..
    } = use_context();
    // A failed save (reorder, delete) is shown here; `load_error` is only for
    // a file that could not be read, which turns editing off.
    let mut save_error = use_signal(|| None::<Message>);
    let mut editing = use_signal(|| None::<Editing>);
    let mut draft = use_signal(ServerDraft::default);
    let mut form_error = use_signal(|| None::<Message>);
    let mut deleting = use_signal(|| None::<Server>);
    let probe = use_signal(|| None::<ProbeState>);
    let OpenServer(mut selected) = use_context();
    let mut search = use_signal(String::new);
    // Names only; the key library holds no secrets on disk.
    let keys = use_hook(|| {
        session
            .peek()
            .as_ref()
            .and_then(library_file)
            .and_then(|file| file.load::<KeyEntry>().ok())
            .unwrap_or_default()
    });
    // The list names no key; it only warns when the server cannot sign in.
    let key_problem = {
        let keys = keys.clone();
        move |id: &Option<String>| -> Option<Text> {
            match id {
                None => Some(Text::IssueNoKey),
                Some(id) if !keys.iter().any(|k| &k.id == id) => Some(Text::IssueKeyDeleted),
                Some(_) => None,
            }
        }
    };

    // A damaged file is never overwritten: saving stays off until it is fixed.
    let writable = store.is_some() && load_error.read().is_none();
    let persist = {
        let store = store.clone();
        move |next: Vec<Server>| -> Result<(), Message> {
            let store = store.as_ref().ok_or(Message::from(Text::NoDataFolder))?;
            store.save(&next).map_err(Message::from)?;
            // Signals are Copy; local copies keep this closure `Fn`.
            let mut list = servers;
            list.set(next);
            let mut saved = save_error;
            saved.set(None);
            Ok(())
        }
    };

    // The page script drags the row and reports the new order on release.
    let start_drag = {
        let persist = persist.clone();
        move |id: String, y: f64| {
            let persist = persist.clone();
            spawn(async move {
                // The script's return value: the new order, or null.
                let page = document::eval(&drag_script(&id, y));
                let Ok(Some(order)) = page.join::<Option<Vec<String>>>().await else {
                    return;
                };
                let mut next = servers.peek().clone();
                if apply_order(&mut next, &order)
                    && let Err(error) = persist(next)
                {
                    save_error.set(Some(error));
                }
            });
        }
    };

    let submit = {
        let persist = persist.clone();
        move |_: FormEvent| {
            let Some(mode) = editing.read().clone() else {
                return;
            };
            let id = match &mode {
                Editing::New => new_id(),
                Editing::Existing(id) => id.clone(),
            };
            let server = match draft.read().validate(id) {
                Ok(server) => server,
                Err(error) => {
                    form_error.set(Some(error.into()));
                    return;
                }
            };
            let mut next = servers.read().clone();
            match mode {
                Editing::New => next.push(server),
                Editing::Existing(id) => {
                    if let Some(slot) = next.iter_mut().find(|s| s.id == id) {
                        *slot = server;
                    }
                }
            }
            match persist(next) {
                Ok(()) => editing.set(None),
                Err(error) => form_error.set(Some(error)),
            }
        }
    };

    let confirm_delete = {
        let persist = persist.clone();
        move |_: ()| {
            let Some(target) = deleting.read().clone() else {
                return;
            };
            let next: Vec<Server> = servers
                .read()
                .iter()
                .filter(|s| s.id != target.id)
                .cloned()
                .collect();
            if let Err(error) = persist(next) {
                save_error.set(Some(error));
            }
            deleting.set(None);
        }
    };

    let trust = {
        let persist = persist.clone();
        move |server: Server, fingerprint: String| {
            // Signals are Copy; a local copy keeps this closure `Fn`.
            let mut probe = probe;
            let mut next = servers.read().clone();
            let Some(slot) = next.iter_mut().find(|s| s.id == server.id) else {
                return;
            };
            slot.host_key = Some(fingerprint);
            let updated = slot.clone();
            match persist(next) {
                Ok(()) => run_probe(session, probe, updated),
                Err(message) => probe.set(Some(ProbeState::Failed {
                    name: server.name,
                    message,
                })),
            }
        }
    };

    let searching = !search.read().trim().is_empty();
    let shown: Vec<Server> = servers
        .read()
        .iter()
        .filter(|s| matches_search(s, &search.read()))
        .cloned()
        .collect();

    let open_server = selected
        .read()
        .as_ref()
        .and_then(|id| servers.read().iter().find(|s| &s.id == id).cloned());

    rsx! {
        if let Some(server) = open_server {
            ServerPage { server, probe }
        } else {
        section { class: "servers",
            div { class: "section-head",
                input {
                    class: "search",
                    r#type: "search",
                    placeholder: t.text(Text::SearchByName),
                    value: "{search}",
                    oninput: move |e| search.set(e.value()),
                }
                button {
                    class: "primary",
                    disabled: !writable,
                    onclick: move |_| {
                        draft.set(ServerDraft { port: "22".into(), ..ServerDraft::default() });
                        form_error.set(None);
                        editing.set(Some(Editing::New));
                    },
                    {t.text(Text::AddServer)}
                }
            }
            if let Some(error) = load_error.read().as_ref() {
                p { class: "error", role: "alert", {t.render(error)} }
            }
            if let Some(error) = save_error.read().as_ref() {
                p { class: "error", role: "alert", {t.render(error)} }
            }
            if servers.read().is_empty() && load_error.read().is_none() {
                p { class: "empty", {t.text(Text::ServersEmpty)} }
            }
            if !servers.read().is_empty() && shown.is_empty() {
                p { class: "empty", {t.text(Text::NothingFound)} }
            }
            ul { class: "server-list",
                for server in shown {
                    ServerRow {
                        key: "{server.id}",
                        key_problem: key_problem(&server.key_id),
                        metrics: metrics.read().get(&server.id).cloned(),
                        writable,
                        searching,
                        on_drag: {
                            let start = start_drag.clone();
                            move |(id, y): (String, f64)| start(id, y)
                        },
                        on_open: move |id| selected.set(Some(id)),
                        on_check: move |server| run_probe(session, probe, server),
                        on_edit: move |server: Server| {
                            draft.set(ServerDraft::from(&server));
                            form_error.set(None);
                            editing.set(Some(Editing::Existing(server.id.clone())));
                        },
                        on_delete: move |server| deleting.set(Some(server)),
                        server,
                    }
                }
            }
        }

        }
        if let Some(mode) = editing.read().clone() {
            ServerForm {
                mode,
                draft,
                error: form_error,
                keys: keys.clone(),
                on_submit: submit.clone(),
                on_cancel: move |_| editing.set(None),
            }
        }

        ProbeDialog {
            probe,
            on_trust: {
                let trust = trust.clone();
                move |(server, fingerprint)| trust(server, fingerprint)
            },
        }

        if let Some(target) = deleting.read().clone() {
            DeleteDialog {
                name: target.name,
                on_confirm: confirm_delete.clone(),
                on_cancel: move |_| deleting.set(None),
            }
        }
    }
}
