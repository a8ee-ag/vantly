//! The add/edit dialog for one rule.

use super::page::Editing;
use crate::{
    forwarding::{KindChoice, RuleDraft},
    i18n::{Message, Text, use_language},
    servers::Server,
};
use dioxus::prelude::*;

#[component]
pub(super) fn RuleForm(
    mode: Editing,
    mut draft: Signal<RuleDraft>,
    servers: Vec<Server>,
    error: Signal<Option<Message>>,
    on_submit: EventHandler<FormEvent>,
    on_cancel: EventHandler<()>,
) -> Element {
    let t = use_language();
    let kind = draft.read().kind;
    rsx! {
        div { class: "overlay",
            form { class: "dialog", onsubmit: move |event| on_submit.call(event),
                h3 { if mode == Editing::New { {t.text(Text::NewRule)} } else { {t.text(Text::Rule)} } }
                label { {t.text(Text::Name)}
                    input { value: "{draft.read().name}", placeholder: "Postgres my-server", oninput: move |e| draft.write().name = e.value() }
                }
                label { {t.text(Text::Server)}
                    select {
                        onchange: move |e| draft.write().server_id = Some(e.value()),
                        for server in servers.iter() {
                            option {
                                key: "{server.id}",
                                value: "{server.id}",
                                selected: draft.read().server_id.as_deref() == Some(server.id.as_str()),
                                "{server.name}"
                            }
                        }
                    }
                }
                div { class: "kind-choice",
                    for (choice, title) in [
                        (KindChoice::Local, t.text(Text::ForwardLocal)),
                        (KindChoice::Remote, t.text(Text::ForwardRemote)),
                        (KindChoice::Socks, t.text(Text::ForwardSocks)),
                    ] {
                        label { class: if kind == choice { "check kind active" } else { "check kind" },
                            input {
                                r#type: "radio",
                                name: "kind",
                                checked: kind == choice,
                                onchange: move |_| draft.write().kind = choice,
                            }
                            "{title}"
                        }
                    }
                }
                match kind {
                    KindChoice::Local => rsx! {
                        p { class: "muted small", {t.text(Text::ForwardLocalHint)} }
                        div { class: "row",
                            label { class: "port", {t.text(Text::FieldMacPort)}
                                input { value: "{draft.read().local_port}", inputmode: "numeric", placeholder: "15432", oninput: move |e| draft.write().local_port = e.value() }
                            }
                            label { class: "grow", {t.text(Text::FieldServerHost)}
                                input { value: "{draft.read().remote_host}", oninput: move |e| draft.write().remote_host = e.value() }
                            }
                            label { class: "port", {t.text(Text::Port)}
                                input { value: "{draft.read().remote_port}", inputmode: "numeric", placeholder: "5432", oninput: move |e| draft.write().remote_port = e.value() }
                            }
                        }
                    },
                    KindChoice::Remote => rsx! {
                        p { class: "muted small", {t.text(Text::ForwardRemoteHint)} }
                        div { class: "row",
                            label { class: "port", {t.text(Text::FieldServerPort)}
                                input { value: "{draft.read().remote_port}", inputmode: "numeric", placeholder: "8080", oninput: move |e| draft.write().remote_port = e.value() }
                            }
                            label { class: "grow", {t.text(Text::FieldMacHost)}
                                input { value: "{draft.read().local_host}", oninput: move |e| draft.write().local_host = e.value() }
                            }
                            label { class: "port", {t.text(Text::Port)}
                                input { value: "{draft.read().local_port}", inputmode: "numeric", placeholder: "3000", oninput: move |e| draft.write().local_port = e.value() }
                            }
                        }
                    },
                    KindChoice::Socks => rsx! {
                        p { class: "muted small", {t.text(Text::ForwardSocksHint)} }
                        label { class: "port", {t.text(Text::FieldMacPort)}
                            input { value: "{draft.read().local_port}", inputmode: "numeric", placeholder: "1080", oninput: move |e| draft.write().local_port = e.value() }
                        }
                    },
                }
                label { class: "check",
                    input {
                        r#type: "checkbox",
                        checked: draft.read().autostart,
                        onchange: move |e| draft.write().autostart = e.checked(),
                    }
                    {t.text(Text::AutostartLabel)}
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
