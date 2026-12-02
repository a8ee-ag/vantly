use super::change::saver;
use crate::{
    i18n::{Message, Text},
    settings::{AUTOLOCK_CHOICES, RainDensity, RainSpeed, Settings},
};
use dioxus::prelude::*;

#[component]
pub(super) fn LockGroup(error: Signal<Option<Message>>, revision: Signal<u32>) -> Element {
    let settings: Signal<Settings> = use_context();
    let t = settings.read().language();
    let lock = settings.read().lock;
    let mut change = saver(settings, error, revision);
    rsx! {
        h3 { class: "settings-title", {t.text(Text::SettingsLock)} }
        div { class: "settings-group",
            label { class: "settings-row",
                span { {t.text(Text::LockAutolock)} }
                select {
                    onchange: move |event| {
                        if let Ok(minutes) = event.value().parse::<u32>() {
                            change(&|s| s.lock.autolock_minutes = minutes);
                        }
                    },
                    for minutes in AUTOLOCK_CHOICES {
                        option {
                            value: "{minutes}",
                            selected: lock.autolock().unwrap_or(0) == minutes,
                            if minutes == 0 {
                                {t.text(Text::LockNever)}
                            } else {
                                {t.render(&Message::from(Text::LockAfterMinutes).with("minutes", minutes))}
                            }
                        }
                    }
                }
            }
            label { class: "settings-row",
                span { {t.text(Text::LockRain)} }
                input {
                    r#type: "checkbox",
                    checked: lock.rain,
                    onchange: move |event| {
                        let on = event.checked();
                        change(&|s| s.lock.rain = on);
                    },
                }
            }
            label { class: "settings-row",
                span { {t.text(Text::LockRainSpeed)} }
                select {
                    disabled: !lock.rain,
                    onchange: move |event| {
                        if let Some(speed) = RainSpeed::ALL.into_iter().find(|s| s.code() == event.value()) {
                            change(&|s| s.lock.speed = speed);
                        }
                    },
                    for speed in RainSpeed::ALL {
                        option { value: speed.code(), selected: lock.speed == speed, {t.text(speed.label())} }
                    }
                }
            }
            label { class: "settings-row",
                span { {t.text(Text::LockRainDensity)} }
                select {
                    disabled: !lock.rain,
                    onchange: move |event| {
                        if let Some(density) = RainDensity::ALL.into_iter().find(|d| d.code() == event.value()) {
                            change(&|s| s.lock.density = density);
                        }
                    },
                    for density in RainDensity::ALL {
                        option { value: density.code(), selected: lock.density == density, {t.text(density.label())} }
                    }
                }
            }
            label { class: "settings-row",
                span { {t.text(Text::LockEasterEggs)} }
                input {
                    r#type: "checkbox",
                    checked: lock.easter_eggs,
                    disabled: !lock.rain,
                    onchange: move |event| {
                        let on = event.checked();
                        change(&|s| s.lock.easter_eggs = on);
                    },
                }
            }
            p { class: "muted small", {t.text(Text::LockHint)} }
        }
    }
}
