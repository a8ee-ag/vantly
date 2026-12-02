use super::change::saver;
use crate::{
    i18n::{Message, Text},
    settings::{POLL_CHOICES, Settings},
};
use dioxus::prelude::*;

#[component]
pub(super) fn Monitoring(error: Signal<Option<Message>>, revision: Signal<u32>) -> Element {
    let settings: Signal<Settings> = use_context();
    let t = settings.read().language();
    let poll = settings.read().poll_seconds();
    let mut change = saver(settings, error, revision);
    rsx! {
        h3 { class: "settings-title", {t.text(Text::SettingsMonitoring)} }
        div { class: "settings-group",
            label { class: "settings-row",
                span { {t.text(Text::SettingsPolling)} }
                select {
                    onchange: move |event| {
                        if let Ok(seconds) = event.value().parse::<u64>() {
                            change(&|s| s.poll_seconds = Some(seconds));
                        }
                    },
                    for seconds in POLL_CHOICES {
                        option { value: "{seconds}", selected: poll == seconds, {t.render(&Message::from(Text::EverySeconds).with("secs", seconds))} }
                    }
                }
            }
            p { class: "muted small", {t.text(Text::SettingsPollingHint)} }
        }
    }
}
