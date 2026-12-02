use super::pending::Pending;
use crate::{
    docker::{Action, Confirmation, MAX_REPLICAS, confirmation},
    i18n::{Message, Text, use_language},
};
use dioxus::prelude::*;

#[component]
pub(super) fn ConfirmDialog(
    pending: Pending,
    production: bool,
    on_typed: EventHandler<String>,
    on_replicas: EventHandler<String>,
    on_cancel: EventHandler<()>,
    on_confirm: EventHandler<()>,
) -> Element {
    let t = use_language();
    let request = pending.resolved();
    let shown = request.clone().unwrap_or_else(|_| pending.request.clone());
    let rules: Confirmation = confirmation(&shown, production);
    let ready = request.is_ok() && rules.accepts(&pending.typed) && !pending.running;
    let action = pending.request.action;
    let danger = action.is_dangerous() || production;
    rsx! {
        div { class: "overlay",
            form {
                class: if production { "dialog alarm" } else { "dialog" },
                onsubmit: move |_| on_confirm.call(()),
                h3 {
                    {t.render(&Message::from(Text::DockerConfirmTitle)
                        .with("action", action.label())
                        .with("target", pending.request.label.as_str()))}
                }
                if production {
                    p { class: "error small", {t.text(Text::ProductionServer)} }
                }
                if let Action::Scale { from, .. } = action {
                    label {
                        {t.render(&Message::from(Text::DockerHowMany).with("from", from).with("max", MAX_REPLICAS))}
                        input {
                            value: "{pending.replicas}",
                            inputmode: "numeric",
                            autofocus: true,
                            oninput: move |e| on_replicas.call(e.value()),
                        }
                    }
                }
                if let Some((before, after)) = rules.change.as_ref() {
                    p { class: "change",
                        {t.render(&Message::from(Text::ChangeBeforeAfter).with("before", before.clone()).with("after", after.clone()))}
                    }
                }
                if let Action::Scale { to: 0, .. } = shown.action {
                    p { class: "error small", {t.text(Text::DockerZeroCopies)} }
                }
                if rules.swarm_hint {
                    p { class: "notice small", {t.text(Text::DockerSwarmHint)} }
                }
                if let Some(name) = rules.type_name.as_ref() {
                    label {
                        {t.render(&Message::from(Text::TypeToConfirm).with("name", name.as_str()))}
                        input {
                            value: "{pending.typed}",
                            autofocus: !matches!(action, Action::Scale { .. }),
                            oninput: move |e| on_typed.call(e.value()),
                        }
                    }
                }
                if let Err(message) = request.as_ref() {
                    if matches!(action, Action::Scale { .. }) {
                        p { class: "muted small", {t.render(message)} }
                    }
                }
                if let Some(error) = pending.error.as_ref() {
                    p { class: "error", role: "alert", {t.render(error)} }
                }
                div { class: "dialog-actions",
                    button { r#type: "button", disabled: pending.running, onclick: move |_| on_cancel.call(()), {t.text(Text::Cancel)} }
                    button {
                        r#type: "submit",
                        class: if danger { "danger" } else { "primary" },
                        disabled: !ready,
                        if pending.running { {t.text(Text::Running)} } else { {t.text(action.label())} }
                    }
                }
            }
        }
    }
}
