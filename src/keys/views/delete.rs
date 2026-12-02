use super::library::with_library_off_thread;
use crate::{
    i18n::{Message, Text, use_language},
    keys::KeyEntry,
    servers::fleet::Fleet,
    storage::JsonFile,
};
use dioxus::prelude::*;

#[component]
pub(super) fn DeleteDialog(
    entry: KeyEntry,
    file: Option<JsonFile>,
    on_done: EventHandler<()>,
    on_cancel: EventHandler<()>,
) -> Element {
    let t = use_language();
    let fleet: Fleet = use_context();
    let mut error = use_signal(|| None::<Message>);
    let mut busy = use_signal(|| false);
    let remove = {
        let id = entry.id.clone();
        move |_| {
            if *busy.peek() {
                return;
            }
            // The fleet holds the list read at unlock; a list that failed to
            // load counts as unknown, so the key stays.
            let servers = match fleet.load_error.peek().clone() {
                Some(message) => {
                    error.set(Some(message));
                    return;
                }
                None => fleet.servers.peek().clone(),
            };
            let (id, file) = (id.clone(), file.clone());
            busy.set(true);
            spawn(async move {
                let result =
                    with_library_off_thread(file, move |library| library.remove(&id, &servers))
                        .await;
                busy.set(false);
                match result {
                    Ok(()) => on_done.call(()),
                    Err(message) => error.set(Some(message)),
                }
            });
        }
    };
    rsx! {
        div { class: "overlay",
            div { class: "dialog",
                h3 { {t.render(&Message::from(Text::DeleteKeyTitle).with("name", entry.name.as_str()))} }
                p { {t.text(Text::DeleteKeyBody)} }
                if let Some(message) = error.read().as_ref() {
                    p { class: "error", role: "alert", {t.render(message)} }
                }
                div { class: "dialog-actions",
                    button { disabled: *busy.read(), onclick: move |_| on_cancel.call(()), {t.text(Text::Cancel)} }
                    button { class: "danger", disabled: *busy.read(), onclick: remove, {t.text(Text::Delete)} }
                }
            }
        }
    }
}
