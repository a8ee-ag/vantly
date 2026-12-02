//! The add/edit dialog: address, user, key, host key, Ansible groups and the
//! production mark.

use crate::{
    i18n::{Message, Text, use_language},
    keys::KeyEntry,
    servers::ServerDraft,
};
use dioxus::prelude::*;

#[derive(Clone, PartialEq)]
pub(super) enum Editing {
    New,
    Existing(String),
}

#[component]
pub(super) fn ServerForm(
    mode: Editing,
    draft: Signal<ServerDraft>,
    error: Signal<Option<Message>>,
    keys: Vec<KeyEntry>,
    on_submit: EventHandler<FormEvent>,
    on_cancel: EventHandler<()>,
) -> Element {
    let t = use_language();
    let mut draft = draft;
    rsx! {
    div { class: "overlay",
        form {
            class: "dialog",
            onsubmit: move |event| on_submit.call(event),
            h3 { if mode == Editing::New { {t.text(Text::NewServer)} } else { {t.text(Text::Server)} } }
            label { {t.text(Text::Name)}
                input { value: "{draft.read().name}", placeholder: t.text(Text::ServerNamePlaceholder), oninput: move |e| draft.write().name = e.value() }
            }
            div { class: "row",
                label { class: "grow", {t.text(Text::Address)}
                    input { value: "{draft.read().host}", placeholder: t.text(Text::AddressPlaceholder), oninput: move |e| draft.write().host = e.value() }
                }
                label { class: "port", {t.text(Text::Port)}
                    input { value: "{draft.read().port}", inputmode: "numeric", oninput: move |e| draft.write().port = e.value() }
                }
            }
            label { {t.text(Text::User)}
                input { value: "{draft.read().user}", placeholder: t.text(Text::UserPlaceholder), oninput: move |e| draft.write().user = e.value() }
            }
            label { {t.text(Text::SshKey)}
                select {
                    onchange: move |e| {
                        let value = e.value();
                        draft.write().key_id = (!value.is_empty()).then_some(value);
                    },
                    option { value: "", selected: draft.read().key_id.is_none(), {t.text(Text::NotChosen)} }
                    for key in keys.iter() {
                        option {
                            key: "{key.id}",
                            value: "{key.id}",
                            selected: draft.read().key_id.as_deref() == Some(key.id.as_str()),
                            "{key.name} ({key.algorithm})"
                        }
                    }
                }
            }
            if keys.is_empty() {
                p { class: "muted small", {t.text(Text::NoKeysHint)} }
            }
            if let Some(fingerprint) = draft.read().host_key.clone() {
                div { class: "fingerprint",
                    span { class: "muted small", {t.text(Text::ConfirmedHostKey)} }
                    code { "{fingerprint}" }
                    button {
                        r#type: "button",
                        class: "link danger",
                        onclick: move |_| draft.write().host_key = None,
                        {t.text(Text::ForgetFingerprint)}
                    }
                    p { class: "muted small",
                        {t.text(Text::ForgetFingerprintHint)}
                    }
                }
            }
            label { {t.text(Text::FieldGroups)}
                input { value: "{draft.read().groups}", placeholder: "web, db", spellcheck: false, oninput: move |e| draft.write().groups = e.value() }
            }
            label { class: "check",
                input {
                    r#type: "checkbox",
                    checked: draft.read().production,
                    onchange: move |e| draft.write().production = e.checked(),
                }
                {t.text(Text::ProductionCheckbox)}
            }
            if let Some(error) = error.read().as_ref() {
                p { class: "error", role: "alert", {t.render(error)} }
            }
            div { class: "dialog-actions",
                button { r#type: "button", onclick: move |_| on_cancel.call(()), {t.text(Text::Cancel)} }
                button { class: "primary", r#type: "submit", {t.text(Text::Save)} }
            }
        }
    }
    }
}
