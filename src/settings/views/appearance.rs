use super::{
    change::saver,
    theme::{VISIBLE_THEME_SCRIPT, theme_from_code},
};
use crate::{
    i18n::{Message, Text},
    settings::{ACCENTS, Language, OverviewArt, Settings, Theme, parse_color},
};
use dioxus::prelude::*;

#[component]
pub(super) fn Appearance(error: Signal<Option<Message>>, revision: Signal<u32>) -> Element {
    let settings: Signal<Settings> = use_context();
    let t = settings.read().language();
    let language = t;
    let art = settings.read().overview_art;
    let accent = settings.read().accent.as_deref().and_then(parse_color);
    let custom = accent
        .as_deref()
        .is_some_and(|a| !ACCENTS.iter().any(|(_, c)| *c == a));
    // A theme fixed by the header button counts as "automatic: off".
    let auto = match settings.read().theme {
        None => "system",
        Some(Theme::Time) => "time",
        Some(Theme::Light | Theme::Dark) => "off",
    };
    let (mut error, mut revision) = (error, revision);
    let mut change = saver(settings, error, revision);
    rsx! {
        h3 { class: "settings-title", {t.text(Text::SettingsAppearance)} }
        div { class: "settings-group",
            label { class: "settings-row",
                span { {t.text(Text::SettingsLanguage)} }
                select {
                    onchange: move |event| {
                        let chosen = if event.value() == "ru" { Language::Russian } else { Language::English };
                        if chosen == language || !settings.peek().language_animation() {
                            change(&|s| s.language = Some(chosen));
                            return;
                        }
                        let eggs = settings.peek().lock.easter_eggs;
                        // Owned by the app, not this page: leaving the
                        // settings during the rain must not lose the switch.
                        dioxus::core::spawn_forever(async move {
                            // Switch when the rain is thickest; if the
                            // script fails, switch anyway.
                            let mut page = document::eval(&crate::desktop::rain::burst(eggs));
                            let _ = page.recv::<String>().await;
                            let outcome = super::change(settings, |s| s.language = Some(chosen));
                            // The page may be gone by now: then there is nowhere to show it.
                            if let Err(message) = outcome
                                && let Ok(mut slot) = error.try_write()
                            {
                                *slot = Some(message);
                                if let Ok(mut revision) = revision.try_write() {
                                    *revision += 1;
                                }
                            }
                        });
                    },
                    option { value: "ru", selected: language == Language::Russian, "{Language::Russian.native_name()}" }
                    option { value: "en", selected: language == Language::English, "{Language::English.native_name()}" }
                }
            }
            label { class: "settings-row",
                span { {t.text(Text::LanguageAnimation)} }
                input {
                    r#type: "checkbox",
                    checked: settings.read().language_animation(),
                    onchange: move |event| {
                        let on = event.checked();
                        change(&|s| s.language_animation = Some(on));
                    },
                }
            }
            label { class: "settings-row",
                span { {t.text(Text::SettingsTheme)} }
                select {
                    title: t.text(Text::ThemeAutoHint),
                    onchange: move |event| {
                        match event.value().as_str() {
                            "system" => change(&|s| s.theme = None),
                            "time" => change(&|s| s.theme = Some(Theme::Time)),
                            // Off keeps whatever is on screen now.
                            _ => {
                                spawn(async move {
                                    let code = document::eval(VISIBLE_THEME_SCRIPT)
                                        .join::<String>()
                                        .await
                                        .unwrap_or_default();
                                    let fixed = theme_from_code(&code);
                                    let outcome = super::change(settings, |s| s.theme = Some(fixed));
                                    if outcome.is_err() {
                                        revision += 1;
                                    }
                                    error.set(outcome.err());
                                });
                            }
                        }
                    },
                    option { value: "off", selected: auto == "off", {t.text(Text::ThemeAutoOff)} }
                    option { value: "system", selected: auto == "system", {t.text(Text::ThemeAutoSystem)} }
                    option { value: "time", selected: auto == "time", {t.text(Text::ThemeTime)} }
                }
            }
            label { class: "settings-row",
                span { {t.text(Text::SettingsArt)} }
                select {
                    onchange: move |event| {
                        if let Some(chosen) = OverviewArt::from_code(&event.value()) {
                            change(&|s| s.overview_art = chosen);
                        }
                    },
                    for choice in OverviewArt::ALL {
                        option { value: choice.code(), selected: art == choice, {t.text(choice.label())} }
                    }
                }
            }
            div { class: "settings-row",
                span { {t.text(Text::SettingsAccent)} }
                div { class: "swatches",
                    button {
                        class: if accent.is_none() { "swatch default active" } else { "swatch default" },
                        title: t.text(Text::AccentDefault),
                        onclick: move |_| change(&|s| s.accent = None),
                    }
                    for (name, color) in ACCENTS {
                        button {
                            class: if accent.as_deref() == Some(color) { "swatch active" } else { "swatch" },
                            style: "background: {color}",
                            title: t.text(name),
                            onclick: move |_| change(&|s| s.accent = Some(color.to_owned())),
                        }
                    }
                    label {
                        class: if custom { "swatch custom active" } else { "swatch custom" },
                        title: t.text(Text::AccentCustom),
                        style: if custom { format!("background: {}", accent.clone().unwrap_or_default()) } else { String::new() },
                        input {
                            r#type: "color",
                            value: "{accent.clone().unwrap_or_else(|| \"#2f6fde\".into())}",
                            onchange: move |event| {
                                if let Some(color) = parse_color(&event.value()) {
                                    change(&|s| s.accent = Some(color.clone()));
                                }
                            },
                        }
                    }
                }
            }
        }
    }
}
