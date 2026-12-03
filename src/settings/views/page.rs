use super::{
    appearance::Appearance, lock::LockGroup, monitoring::Monitoring, playbooks::PlaybooksGroup,
};
use crate::{i18n::Message, settings::Settings};
use dioxus::prelude::*;

#[component]
pub fn SettingsPage() -> Element {
    let settings: Signal<Settings> = use_context();
    let error = use_signal(|| None::<Message>);
    // A failed save leaves a control showing what was not saved; a new
    // revision rebuilds the controls from the settings actually in effect.
    let revision = use_signal(|| 0u32);
    // The page itself follows the language as soon as it is picked.
    let t = settings.read().language();
    rsx! {
        for generation in std::iter::once(*revision.read()) {
            section { key: "{generation}", class: "servers settings",
                Appearance { error, revision }
                LockGroup { error, revision }
                Monitoring { error, revision }
                PlaybooksGroup { error, revision }
                if let Some(message) = error.read().as_ref() {
                    p { class: "error", role: "alert", {t.render(message)} }
                }
            }
        }
    }
}
