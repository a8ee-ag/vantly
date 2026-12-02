use super::library::with_library_off_thread;
use crate::{
    desktop::Session,
    i18n::{Message, Text, use_language},
    keys::KeyEntry,
    storage::JsonFile,
};
use dioxus::prelude::*;

#[component]
pub(super) fn GenerateDialog(
    session: Session,
    file: Option<JsonFile>,
    on_done: EventHandler<KeyEntry>,
    on_cancel: EventHandler<()>,
) -> Element {
    let t = use_language();
    let mut name = use_signal(String::new);
    let mut error = use_signal(|| None::<Message>);
    let mut busy = use_signal(|| false);
    let submit = move |event: FormEvent| {
        event.prevent_default();
        if *busy.peek() {
            return;
        }
        let Some(key) = session.peek().clone() else {
            return;
        };
        let key_name = name.peek().clone();
        let file = file.clone();
        busy.set(true);
        spawn(async move {
            let result =
                with_library_off_thread(file, move |library| library.generate(&key, &key_name))
                    .await;
            busy.set(false);
            match result {
                Ok(entry) => on_done.call(entry),
                Err(message) => error.set(Some(message)),
            }
        });
    };
    rsx! {
        div { class: "overlay",
            form { class: "dialog", onsubmit: submit,
                h3 { {t.text(Text::NewKey)} }
                p { class: "muted", {t.text(Text::NewKeyHint)} }
                label { {t.text(Text::Name)}
                    input { value: "{name}", placeholder: t.text(Text::NewKeyPlaceholder), oninput: move |e| name.set(e.value()) }
                }
                if let Some(message) = error.read().as_ref() {
                    p { class: "error", role: "alert", {t.render(message)} }
                }
                div { class: "dialog-actions",
                    button { r#type: "button", disabled: *busy.read(), onclick: move |_| on_cancel.call(()), {t.text(Text::Cancel)} }
                    button { class: "primary", r#type: "submit", disabled: *busy.read(), {t.text(Text::Create)} }
                }
            }
        }
    }
}
