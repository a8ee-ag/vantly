use super::library::with_library;
use crate::{
    i18n::{Message, Text, use_language},
    keys::KeyEntry,
    storage::JsonFile,
};
use dioxus::prelude::*;

#[component]
pub(super) fn RenameDialog(
    entry: KeyEntry,
    file: Option<JsonFile>,
    on_done: EventHandler<()>,
    on_cancel: EventHandler<()>,
) -> Element {
    let t = use_language();
    let mut name = use_signal(|| entry.name.clone());
    let mut error = use_signal(|| None::<Message>);
    let submit = move |event: FormEvent| {
        event.prevent_default();
        match with_library(&file, |library| library.rename(&entry.id, &name.peek())) {
            Ok(()) => on_done.call(()),
            Err(message) => error.set(Some(message)),
        }
    };
    rsx! {
        div { class: "overlay",
            form { class: "dialog", onsubmit: submit,
                h3 { {t.text(Text::RenameKey)} }
                label { {t.text(Text::Name)}
                    input { value: "{name}", oninput: move |e| name.set(e.value()) }
                }
                if let Some(message) = error.read().as_ref() {
                    p { class: "error", role: "alert", {t.render(message)} }
                }
                div { class: "dialog-actions",
                    button { r#type: "button", onclick: move |_| on_cancel.call(()), {t.text(Text::Cancel)} }
                    button { class: "primary", r#type: "submit", {t.text(Text::Save)} }
                }
            }
        }
    }
}
