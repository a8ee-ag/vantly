//! Shown over the greyed-out section when playbooks cannot run here: what is
//! wrong, how to fix it, and a way to put the section out of sight.

use super::{files::export_to_folder, install::InstallDialog, page::Shelf};
use crate::{
    i18n::{Message, Text, use_language},
    settings::{Settings, views::change},
};
use dioxus::prelude::*;
use vantly_core::ansible::{Readiness, own::OwnAnsible};
use vantly_platform::copy;

/// Where Vantly has no files of its own to install.
const INSTALL: &str = "brew install ansible";

fn reason(problem: &Readiness) -> Message {
    match problem {
        // `Ready` is never shown here.
        Readiness::Missing | Readiness::Ready => Text::BlockedMissing.into(),
        Readiness::Unsupported => Text::BlockedUnsupported.into(),
        Readiness::Incomplete => Text::BlockedIncomplete.into(),
        Readiness::Broken(why) => Message::from(Text::BlockedBroken).with("reason", why.clone()),
    }
}

#[component]
pub(super) fn Blocked(problem: Readiness, on_hide: EventHandler<()>) -> Element {
    let t = use_language();
    let settings: Signal<Settings> = use_context();
    let shelf: Shelf = use_context();
    let mut steps = use_signal(|| false);
    let mut notice = use_signal(|| None::<(bool, Message)>);

    rsx! {
        div { class: "blocked-card", role: "alert",
            h3 { {t.text(Text::BlockedTitle)} }
            p { {t.render(&reason(&problem))} }
            if problem != Readiness::Unsupported {
                button { class: "primary", onclick: move |_| steps.set(true), {t.text(Text::BlockedInstall)} }
            }
            if *steps.read() && !OwnAnsible::supported() {
                p { {t.text(Text::BlockedInstallHow)} }
                div { class: "blocked-command",
                    code { {INSTALL} }
                    button {
                        onclick: move |_| {
                            if let Err(error) = copy(INSTALL) {
                                notice.set(Some((false, Message::raw(error.0))));
                            }
                        },
                        {t.text(Text::Copy)}
                    }
                }
            }
            button {
                onclick: move |_| match change(settings, |s| s.playbooks = Some(false)) {
                    Ok(()) => on_hide.call(()),
                    Err(message) => notice.set(Some((false, message))),
                },
                {t.text(Text::BlockedHide)}
            }
            p { {t.text(Text::BlockedHideHint)} }
            if !shelf.list.read().is_empty() {
                button {
                    class: "link",
                    onclick: move |_| export_to_folder(shelf, t, notice),
                    {t.text(Text::BlockedExport)}
                }
            }
            if let Some((ok, message)) = notice.read().as_ref() {
                p { class: if *ok { "notice small" } else { "error small" }, role: "status", {t.render(message)} }
            }
        }
        if *steps.read() && OwnAnsible::supported() {
            InstallDialog { on_close: move |_| steps.set(false) }
        }
    }
}
