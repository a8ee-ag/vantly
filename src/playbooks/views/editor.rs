//! One playbook in the editor: its name, CodeMirror with hints, saving
//! (button or ⌘S) and Ansible's own syntax check after each save.

use super::{
    files::now,
    hints::{load_modules, load_params, phrases},
    page::Shelf,
    script::{FromEditor, ToEditor, dispose, init, script},
};
use crate::{
    i18n::{Message, Text, use_language},
    playbooks::{Playbook, check_name, check_text},
    servers::new_id,
};
use dioxus::prelude::*;
use std::{cell::RefCell, rc::Rc};
use tokio::sync::mpsc;
use vantly_core::ansible::{error_line, find_ansible, secret_asks, syntax_check};
use vantly_platform::blocking;

#[derive(Clone, Copy, PartialEq)]
enum Tone {
    Good,
    Warn,
    Bad,
    Busy,
}

#[component]
pub(super) fn Editor(id: Option<String>, on_close: EventHandler<()>) -> Element {
    let t = use_language();
    let shelf: Shelf = use_context();
    let start: Option<Playbook> = id
        .as_ref()
        .and_then(|id| shelf.list.peek().iter().find(|p| &p.id == id).cloned());
    // A new playbook gets its id on the first save.
    let mut current = use_signal(|| id.clone());
    let mut name = use_signal(|| start.as_ref().map(|p| p.name.clone()).unwrap_or_default());
    let mut dirty = use_signal(|| false);
    let mut status = use_signal(|| None::<(Tone, Message)>);
    let mut leaving = use_signal(|| false);
    let element = use_hook(new_id);
    // Messages for the page from handlers and background work.
    let (outbox, inbox) = use_hook(|| {
        let (sender, receiver) = mpsc::unbounded_channel::<ToEditor>();
        (sender, Rc::new(RefCell::new(Some(receiver))))
    });

    let save = {
        let outbox = outbox.clone();
        move |text: String| {
            let checked = check_name(&name.peek())
                .map_err(Message::from)
                .and_then(|checked| check_text(&text).map(|_| checked).map_err(Message::from));
            let named = match checked {
                Ok(named) => named,
                Err(message) => return status.set(Some((Tone::Bad, message))),
            };
            let id = current.peek().clone().unwrap_or_else(new_id);
            let mut next = shelf.list.peek().clone();
            let entry = Playbook {
                id: id.clone(),
                name: named,
                text: text.clone(),
                updated: now(),
            };
            match next.iter_mut().find(|p| p.id == id) {
                Some(slot) => *slot = entry,
                None => next.push(entry),
            }
            if let Err(message) = shelf.save(next) {
                return status.set(Some((Tone::Bad, message)));
            }
            current.set(Some(id));
            dirty.set(false);
            let _ = outbox.send(ToEditor::Saved);
            status.set(Some((Tone::Busy, Text::PlaybookChecking.into())));
            let outbox = outbox.clone();
            spawn(async move {
                let checked =
                    blocking(move || find_ansible().map(|ansible| syntax_check(&ansible, &text)))
                        .await;
                let (tone, message, line) = match checked.flatten() {
                    None => (Tone::Warn, Text::PlaybookSavedUnchecked.into(), 0),
                    Some(Ok(())) => (Tone::Good, Text::PlaybookSavedChecked.into(), 0),
                    Some(Err(problem)) => {
                        let line = match &problem {
                            Message::Raw(text) => error_line(text).unwrap_or(0),
                            _ => 0,
                        };
                        (
                            Tone::Bad,
                            Message::from(Text::PlaybookSavedWithErrors).with("errors", problem),
                            line,
                        )
                    }
                };
                let _ = outbox.send(ToEditor::Mark { line });
                status.set(Some((tone, message)));
            });
        }
    };

    use_future({
        let (outbox, inbox, element, save) =
            (outbox.clone(), inbox.clone(), element.clone(), save.clone());
        let text = start
            .as_ref()
            .map(|p| p.text.clone())
            .unwrap_or_else(|| super::NEW_PLAYBOOK.to_owned());
        move || {
            let (outbox, element, mut save, text) =
                (outbox.clone(), element.clone(), save.clone(), text.clone());
            let inbox = inbox.borrow_mut().take();
            async move {
                let Some(mut inbox) = inbox else { return };
                let mut page = document::eval(&script(&element));
                loop {
                    match page.recv::<FromEditor>().await {
                        Ok(FromEditor::Loaded) => break,
                        Ok(_) => continue,
                        Err(_) => return,
                    }
                }
                let _ = page.send(init(text, phrases(t)));
                load_modules(shelf, outbox.clone());
                loop {
                    tokio::select! {
                        message = page.recv::<FromEditor>() => match message {
                            Ok(FromEditor::Changed) => dirty.set(true),
                            Ok(FromEditor::Params { module }) => load_params(module, outbox.clone()),
                            Ok(FromEditor::Text { text, save: true }) => save(text),
                            Ok(_) => {}
                            Err(_) => break,
                        },
                        out = inbox.recv() => match out {
                            Some(message) => { let _ = page.send(message); }
                            None => break,
                        },
                    }
                }
            }
        }
    });
    use_drop({
        let element = element.clone();
        move || {
            document::eval(&dispose(&element));
        }
    });

    let saved_text = current
        .read()
        .as_ref()
        .and_then(|id| {
            shelf
                .list
                .read()
                .iter()
                .find(|p| &p.id == id)
                .map(|p| p.text.clone())
        })
        .unwrap_or_default();
    let asks = secret_asks(&saved_text);
    let writable = shelf.load_error.read().is_none();

    rsx! {
        section { class: "servers playbook-editor",
            div { class: "editor-head",
                button { onclick: move |_| if *dirty.peek() { leaving.set(true) } else { on_close.call(()) }, "← " {t.text(Text::PlaybooksBack)} }
                input {
                    class: "editor-name",
                    value: "{name}",
                    placeholder: t.text(Text::PlaybookNamePlaceholder),
                    oninput: move |e| {
                        name.set(e.value());
                        dirty.set(true);
                    },
                }
                if *dirty.read() {
                    span { class: "muted small", {t.text(Text::PlaybookUnsaved)} }
                }
                button {
                    class: "primary",
                    disabled: !writable,
                    onclick: { let outbox = outbox.clone(); move |_| { let _ = outbox.send(ToEditor::Get); } },
                    {t.text(Text::Save)}
                }
            }
            if let Some((tone, message)) = status.read().as_ref() {
                pre {
                    class: match tone { Tone::Good => "editor-status good", Tone::Warn => "editor-status warn", Tone::Bad => "editor-status bad", Tone::Busy => "editor-status" },
                    role: "status",
                    {t.render(message)}
                }
            }
            if !asks.is_empty() {
                p { class: "muted small",
                    {t.text(Text::PlaybookAsksFor)}
                    for ask in asks {
                        span { class: "badge", title: "{ask.label}", "🔑 {ask.name}" }
                    }
                }
            }
            div { id: "playbook-editor-{element}", class: "editor-host" }
            p { class: "muted small", {t.text(Text::EditorKeys)} }
        }
        if *leaving.read() {
            div { class: "overlay",
                div { class: "dialog",
                    h3 { {t.text(Text::PlaybookLeaveTitle)} }
                    p { {t.text(Text::PlaybookLeaveBody)} }
                    div { class: "dialog-actions",
                        button { onclick: move |_| leaving.set(false), {t.text(Text::Cancel)} }
                        button { class: "danger", onclick: move |_| on_close.call(()), {t.text(Text::PlaybookLeave)} }
                    }
                }
            }
        }
    }
}
