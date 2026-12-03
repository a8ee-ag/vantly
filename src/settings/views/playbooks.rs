use super::{ansible::OwnAnsibleRow, change::saver};
use crate::{
    i18n::{Message, Text},
    settings::Settings,
};
use dioxus::prelude::*;

#[component]
pub(super) fn PlaybooksGroup(error: Signal<Option<Message>>, revision: Signal<u32>) -> Element {
    let settings: Signal<Settings> = use_context();
    let t = settings.read().language();
    let shown = settings.read().playbooks();
    let mut change = saver(settings, error, revision);
    rsx! {
        h3 { class: "settings-title", {t.text(Text::SectionPlaybooks)} }
        div { class: "settings-group",
            label { class: "settings-row",
                span { {t.text(Text::SettingsShowPlaybooks)} }
                input {
                    r#type: "checkbox",
                    checked: shown,
                    onchange: move |event| {
                        let on = event.checked();
                        change(&|s| s.playbooks = Some(on));
                    },
                }
            }
            OwnAnsibleRow {}
            p { class: "muted small", {t.text(Text::SettingsPlaybooksHint)} }
        }
    }
}
