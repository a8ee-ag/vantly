//! Vantly's own copy of Ansible: extensions, update, removal.

use crate::{
    i18n::{Message, Text},
    playbooks::{installer::Installer, runs::Runs, views::InstallDialog},
    settings::Settings,
};
use dioxus::prelude::*;
use vantly_core::ansible::own::OwnAnsible;

#[component]
pub(super) fn OwnAnsibleRow() -> Element {
    let settings: Signal<Settings> = use_context();
    let t = settings.read().language();
    let installer: Installer = use_context();
    let runs: Runs = use_context();
    let mut choosing = use_signal(|| false);
    let mut removing = use_signal(|| false);
    let mut error = use_signal(|| None::<Message>);
    let installed = installer.installed.read().clone();
    let idle = !installer.busy() && !runs.live();
    if !OwnAnsible::supported() {
        return rsx! {};
    }

    rsx! {
        div { class: "settings-row",
            span {
                {t.text(match &installed {
                    Some(copy) if copy.outdated() => Text::OwnOutdated,
                    Some(_) => Text::OwnInstalled,
                    None => Text::OwnMissing,
                })}
            }
            div { class: "server-actions",
                button {
                    onclick: move |_| choosing.set(true),
                    {t.text(match &installed {
                        Some(copy) if copy.outdated() => Text::InstallUpdate,
                        Some(_) => Text::OwnExtensions,
                        None => Text::InstallStart,
                    })}
                }
                if installed.is_some() {
                    button {
                        class: "danger",
                        disabled: !idle,
                        onclick: move |_| removing.set(true),
                        {t.text(Text::OwnRemove)}
                    }
                }
            }
        }
        if let Some(message) = error.read().as_ref() {
            p { class: "error", role: "alert", {t.render(message)} }
        }
        if *choosing.read() {
            InstallDialog { on_close: move |_| choosing.set(false) }
        }
        if *removing.read() {
            div { class: "overlay",
                div { class: "dialog",
                    h3 { {t.text(Text::OwnRemoveTitle)} }
                    p { {t.text(Text::OwnRemoveBody)} }
                    div { class: "dialog-actions",
                        button { onclick: move |_| removing.set(false), {t.text(Text::Cancel)} }
                        button {
                            class: "danger",
                            onclick: move |_| {
                                removing.set(false);
                                spawn(async move { error.set(installer.remove().await.err()) });
                            },
                            {t.text(Text::OwnRemove)}
                        }
                    }
                }
            }
        }
    }
}
