//! Banners above every section: data just sealed, settings not read or saved.

use super::SettingsProblem;
use crate::i18n::{Text, use_language};
use dioxus::prelude::*;

/// Set once when an unlock sealed files from before encryption.
#[derive(Clone, Copy)]
pub(super) struct SealedNotice(pub(super) Signal<bool>);

#[component]
pub(super) fn Banners() -> Element {
    let t = use_language();
    let SealedNotice(mut sealed_notice) = use_context();
    let SettingsProblem(mut settings_problem) = use_context();
    rsx! {
        if *sealed_notice.read() {
            div { class: "sealed-notice", role: "status",
                p { class: "notice", {t.text(Text::DataSealed)} }
                button {
                    class: "icon-button",
                    title: t.text(Text::Close),
                    onclick: move |_| sealed_notice.set(false),
                    "✕"
                }
            }
        }
        if let Some(problem) = settings_problem.read().as_ref() {
            div { class: "sealed-notice", role: "alert",
                p { class: "error", {t.render(problem)} }
                button {
                    class: "icon-button",
                    title: t.text(Text::Close),
                    onclick: move |_| settings_problem.set(None),
                    "✕"
                }
            }
        }
    }
}
