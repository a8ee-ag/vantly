use super::{form::RuleForm, status::status};
use crate::{
    desktop::Session,
    forwarding::{Rule, RuleDraft, check_rules, manager::Forwards, rules_file},
    i18n::{Message, Text, use_language},
    servers::{fleet::Fleet, new_id},
};
use dioxus::prelude::*;

#[derive(Clone, PartialEq)]
pub(super) enum Editing {
    New,
    Existing(String),
}

#[component]
pub fn ForwardsPage() -> Element {
    let t = use_language();
    let Forwards {
        rules,
        load_error,
        mut active,
        states,
    } = use_context();
    // A failed save leaves the list as it was; unlike `load_error` it does
    // not switch editing off.
    let mut save_error = use_signal(|| None::<Message>);
    let fleet: Fleet = use_context();
    let mut editing = use_signal(|| None::<Editing>);
    let mut draft = use_signal(RuleDraft::default);
    let mut form_error = use_signal(|| None::<Message>);
    let mut deleting = use_signal(|| None::<Rule>);
    let session: Session = use_context();
    let writable =
        session.read().as_ref().and_then(rules_file).is_some() && load_error.read().is_none();
    // Only servers that can sign in can carry a tunnel.
    let servers: Vec<_> = fleet
        .servers
        .read()
        .iter()
        .filter(|s| s.key_id.is_some())
        .cloned()
        .collect();
    let server_name = {
        let all = fleet.servers.read().clone();
        move |id: &str| {
            all.iter()
                .find(|s| s.id == id)
                .map(|s| s.name.clone())
                .unwrap_or_else(|| t.text(Text::ServerGone).into())
        }
    };

    let persist = move |next: Vec<Rule>| -> Result<(), Message> {
        let key = session
            .peek()
            .clone()
            .ok_or(Message::from(Text::AppLocked))?;
        let file = rules_file(&key).ok_or(Message::from(Text::NoDataFolder))?;
        file.save(&next).map_err(|error| {
            Message::from(Text::ForwardSaveFailed).with("reason", Message::from(error))
        })?;
        let (mut list, mut failed) = (rules, save_error);
        list.set(next);
        failed.set(None);
        Ok(())
    };

    let submit = move |event: FormEvent| {
        event.prevent_default();
        let Some(mode) = editing.read().clone() else {
            return;
        };
        let id = match &mode {
            Editing::New => new_id(),
            Editing::Existing(id) => id.clone(),
        };
        let others: Vec<Rule> = rules
            .read()
            .iter()
            .filter(|r| r.id != id)
            .cloned()
            .collect();
        let rule = match draft.read().validate(id.clone(), &others) {
            Ok(rule) => rule,
            Err(error) => {
                form_error.set(Some(error.into()));
                return;
            }
        };
        let mut next = rules.read().clone();
        match mode {
            Editing::New => {
                next.push(rule);
                // A new rule starts right away; that is why it was added.
                active.write().insert(id);
            }
            Editing::Existing(id) => {
                if let Some(slot) = next.iter_mut().find(|r| r.id == id) {
                    *slot = rule;
                }
            }
        }
        match persist(next) {
            Ok(()) => editing.set(None),
            Err(error) => form_error.set(Some(error)),
        }
    };

    let confirm_delete = move |_| {
        let Some(target) = deleting.read().clone() else {
            return;
        };
        let next: Vec<Rule> = rules
            .read()
            .iter()
            .filter(|r| r.id != target.id)
            .cloned()
            .collect();
        // Still saved on failure: it stays as it was, switch included.
        match persist(next) {
            Ok(()) => {
                active.write().remove(&target.id);
            }
            Err(error) => save_error.set(Some(error)),
        }
        deleting.set(None);
    };
    let (_, bad) = check_rules(&rules.read());
    let invalid = move |id: &str| -> Option<Message> {
        bad.iter()
            .find(|(bad_id, _)| bad_id == id)
            .map(|(_, error)| {
                Message::from(Text::ForwardRuleInvalid).with("reason", Message::from(error))
            })
    };

    rsx! {
        section { class: "servers forwards",
            div { class: "section-head",
                p { class: "muted small",
                    {t.text(Text::ForwardsIntro)}
                }
                button {
                    class: "primary",
                    disabled: !writable || servers.is_empty(),
                    onclick: {
                        let first = servers.first().map(|s| s.id.clone());
                        move |_| {
                            draft.set(RuleDraft { server_id: first.clone(), ..RuleDraft::default() });
                            form_error.set(None);
                            editing.set(Some(Editing::New));
                        }
                    },
                    {t.text(Text::AddRule)}
                }
            }
            if let Some(error) = load_error.read().as_ref() {
                p { class: "error", role: "alert", {t.render(error)} }
            }
            if let Some(error) = save_error.read().as_ref() {
                p { class: "error", role: "alert", {t.render(error)} }
            }
            if servers.is_empty() {
                p { class: "empty", {t.text(Text::ForwardsNeedServer)} }
            } else if rules.read().is_empty() {
                p { class: "empty", {t.text(Text::ForwardsEmpty)} }
            }
            ul { class: "server-list",
                for rule in rules.read().iter().cloned() {
                    {
                        let on = active.read().contains(&rule.id);
                        let (class, text) =
                            status(t, on, states.read().get(&rule.id), invalid(&rule.id).as_ref());
                        rsx! {
                            li { key: "{rule.id}", class: "server rule",
                                label { class: "switch", title: if on { t.text(Text::TurnOff) } else { t.text(Text::TurnOn) },
                                    input {
                                        r#type: "checkbox",
                                        checked: on,
                                        onchange: {
                                            let id = rule.id.clone();
                                            move |event: FormEvent| {
                                                if event.checked() {
                                                    active.write().insert(id.clone());
                                                } else {
                                                    active.write().remove(&id);
                                                }
                                            }
                                        },
                                    }
                                    span { class: "switch-track" }
                                }
                                div { class: "server-main",
                                    span { class: "server-name", "{rule.name}" }
                                    span { class: "badge", {t.text(rule.kind.label())} }
                                    span { class: "muted small", "{server_name(&rule.server_id)}" }
                                    if rule.autostart {
                                        span { class: "muted small", {format!("· {}", t.text(Text::Autostart))} }
                                    }
                                    div { class: "rule-line",
                                        code { {t.render(&rule.kind.summary())} }
                                        span { class: "small {class}", "{text}" }
                                    }
                                }
                                div { class: "server-actions",
                                    button {
                                        disabled: !writable,
                                        onclick: {
                                            let rule = rule.clone();
                                            move |_| {
                                                draft.set(RuleDraft::from(&rule));
                                                form_error.set(None);
                                                editing.set(Some(Editing::Existing(rule.id.clone())));
                                            }
                                        },
                                        {t.text(Text::Edit)}
                                    }
                                    button {
                                        class: "danger",
                                        disabled: !writable,
                                        onclick: {
                                            let rule = rule.clone();
                                            move |_| deleting.set(Some(rule.clone()))
                                        },
                                        {t.text(Text::Delete)}
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
        if let Some(mode) = editing.read().clone() {
            RuleForm {
                mode,
                draft,
                servers: servers.clone(),
                error: form_error,
                on_submit: submit,
                on_cancel: move |_| editing.set(None),
            }
        }

        if let Some(target) = deleting.read().clone() {
            div { class: "overlay",
                div { class: "dialog",
                    h3 { {t.render(&Message::from(Text::DeleteRuleTitle).with("name", target.name.as_str()))} }
                    p { {t.text(Text::DeleteRuleBody)} }
                    div { class: "dialog-actions",
                        button { onclick: move |_| deleting.set(None), {t.text(Text::Cancel)} }
                        button { class: "danger", onclick: confirm_delete, {t.text(Text::Delete)} }
                    }
                }
            }
        }
    }
}
