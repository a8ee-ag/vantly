use super::{
    autolock::use_autolock,
    banners::{Banners, SealedNotice},
    lock::LockScreen,
    symbol::{Icon, Symbol},
};
use crate::{
    forwarding::{manager::use_forwards, views::ForwardsPage},
    i18n::{Message, Text},
    keys::views::KeyList,
    listener::{manager::use_listeners, views::ListenerPage},
    overview::views::Overview,
    playbooks::{
        installer::use_installer, ready::use_ansible_ready, runs::use_runs, views::PlaybooksPage,
    },
    servers::{
        fleet::use_fleet,
        views::{OpenServer, ServerList},
    },
    settings::{
        self, Dock, Settings,
        views::{SettingsPage, TOGGLE_THEME_SCRIPT, apply_theme, change, theme_from_code},
    },
    terminal::{
        Tabs,
        views::{DISPOSE_ALL, TerminalPanel, Terminals},
    },
};
use dioxus::prelude::*;
use std::rc::Rc;
use vantly_core::ansible::Readiness;
use vantly_secrets::SessionKey;

const CSS: &str = include_str!("../../assets/app.css");

/// The open session key; `None` while locked. Shared with every screen.
pub type Session = Signal<Option<SessionKey>>;

/// The banner for settings that could not be read or saved.
#[derive(Clone, Copy)]
pub struct SettingsProblem(pub Signal<Option<Message>>);

#[derive(Clone, Copy, PartialEq)]
enum Section {
    Overview,
    Servers,
    Keys,
    Forwards,
    Listener,
    Playbooks,
    Settings,
}

impl Section {
    fn title(self) -> Text {
        match self {
            Self::Overview => Text::SectionOverview,
            Self::Servers => Text::SectionServers,
            Self::Keys => Text::SectionKeys,
            Self::Forwards => Text::SectionForwards,
            Self::Listener => Text::SectionListener,
            Self::Playbooks => Text::SectionPlaybooks,
            Self::Settings => Text::SectionSettings,
        }
    }
}

/// Buttons inside a drag area must not start a window drag.
fn keep_click(event: MouseEvent) {
    event.stop_propagation();
}

#[component]
pub fn App() -> Element {
    let mut session: Session = use_context_provider(|| Signal::new(None));
    use_context_provider(|| SealedNotice(Signal::new(false)));
    let loaded = use_hook(|| Rc::new(settings::load()));
    // Owned by the root scope, above `App`: the language switch finishes in a
    // task owned by the root (`spawn_forever`) and saves through it.
    let preferences: Signal<Settings> = use_context_provider(|| {
        Signal::new_in_scope(loaded.as_ref().clone().unwrap_or_default(), ScopeId::ROOT)
    });
    // An unreadable settings file, or a setting that could not be saved;
    // shared so any screen that saves a setting can show its error here.
    let SettingsProblem(mut settings_problem) =
        use_context_provider(|| SettingsProblem(Signal::new(loaded.as_ref().clone().err())));
    // The window's head applied the saved theme before the first paint; this
    // follows later changes.
    use_effect(move || apply_theme(preferences.read().theme));
    // Metrics run here, not in a section: switching sections keeps them going.
    use_fleet(session, preferences);
    let t = preferences.read().language();
    use_forwards(session);
    use_listeners(session);
    let runs = use_runs(session);
    let ansible = use_ansible_ready(session, preferences);
    use_installer(ansible);
    // A hidden section stays in sight while a run goes on: it has the Stop.
    let show_playbooks = use_memo(move || preferences.read().playbooks() || runs.live());
    let mut section = use_signal(|| Section::Overview);
    let OpenServer(mut open_server) =
        use_context_provider(|| OpenServer(Signal::new(None::<String>)));
    // Where the settings close back to.
    let mut previous = use_signal(|| Section::Overview);
    let mut toggle_settings = move || {
        let now = *section.peek();
        if now == Section::Settings {
            let back = *previous.peek();
            let gone = back == Section::Playbooks && !*show_playbooks.peek();
            section.set(if gone { Section::Overview } else { back });
        } else {
            previous.set(now);
            section.set(Section::Settings);
        }
    };
    let mut sidebar = use_signal(|| true);
    let mut terminals: Terminals = use_context_provider(|| Signal::new(Tabs::default()));
    // Locking closes every terminal along with its connection, and the page
    // drops their scrollback.
    use_effect(move || {
        if session.read().is_none() {
            document::eval(DISPOSE_ALL);
            if *terminals.peek() != Tabs::default() {
                terminals.set(Tabs::default());
            }
        }
    });
    let record = use_autolock(session, preferences);
    let unlocked = session.read().is_some();
    let current = *section.read();
    let problem = ansible.problem();
    let no_ansible = problem.is_some();
    let badge = match problem {
        Some(Readiness::Unsupported) => Text::BlockedUnsupported,
        _ => Text::BlockedBadge,
    };
    let nav_item = move |target: Section, icon: Icon| {
        let blocked = target == Section::Playbooks && no_ansible;
        let active = if current == target { " active" } else { "" };
        let faded = if blocked { " blocked-item" } else { "" };
        rsx! {
            button {
                class: "nav-item{active}{faded}",
                title: if blocked { t.text(badge) },
                onclick: move |_| {
                    // The nav item always shows the section's start, not a server page.
                    open_server.set(None);
                    section.set(target);
                },
                Symbol { icon }
                span { {t.text(target.title())} }
                if blocked {
                    span { class: "blocked-sign", Symbol { icon: Icon::Warning } }
                }
            }
        }
    };
    let terminal_on = !terminals.read().hidden;
    // A full-area terminal covers the section only while it is shown.
    let stage = match preferences.read().terminal.dock {
        // Collapsed, the tab bar always sits at the bottom.
        Dock::Right if terminal_on => "stage dock-right",
        Dock::Full if terminal_on => "stage dock-full",
        _ => "stage dock-bottom",
    };

    rsx! {
        style { "{CSS}" }
        // After the base CSS and with the same selectors, so it wins in every
        // theme (see `accent_css`); colours are validated.
        style { "{preferences.read().accent_css()}" }
        main {
            class: if cfg!(target_os = "macos") { "app macos" } else { "app" },
            if unlocked {
                if *sidebar.read() {
                    aside { class: "sidebar",
                        // The title bar is see-through: these bars move the window.
                        div { class: "sidebar-top", onmousedown: move |_| dioxus::desktop::window().drag(),
                            button {
                                class: if current == Section::Settings { "icon-button active" } else { "icon-button" },
                                title: t.text(Text::SectionSettings),
                                onmousedown: keep_click,
                                onclick: move |_| toggle_settings(),
                                Symbol { icon: Icon::Settings }
                            }
                            button {
                                class: "icon-button",
                                title: t.text(Text::HideSidebar),
                                onmousedown: keep_click,
                                onclick: move |_| sidebar.set(false),
                                Symbol { icon: Icon::Sidebar }
                            }
                        }
                        nav { class: "nav",
                            {nav_item(Section::Overview, Icon::Overview)}
                            p { class: "nav-group", {t.text(Text::NavResources)} }
                            {nav_item(Section::Servers, Icon::Server)}
                            {nav_item(Section::Keys, Icon::Key)}
                            p { class: "nav-group", {t.text(Text::NavTools)} }
                            {nav_item(Section::Forwards, Icon::Forward)}
                            {nav_item(Section::Listener, Icon::Listen)}
                            if *show_playbooks.read() {
                                {nav_item(Section::Playbooks, Icon::Playbook)}
                            }
                            p { class: "nav-group", {t.text(Text::Terminal)} }
                            button {
                                class: if terminal_on { "nav-item active" } else { "nav-item" },
                                onclick: move |_| terminals.write().toggle(),
                                Symbol { icon: Icon::Terminal }
                                span { {t.text(Text::Terminal)} }
                            }
                        }
                    }
                }
                div { class: "workspace",
                    header {
                        class: if *sidebar.read() { "pagebar" } else { "pagebar no-sidebar" },
                        onmousedown: move |_| dioxus::desktop::window().drag(),
                        if !*sidebar.read() {
                            button {
                                class: "icon-button",
                                title: t.text(Text::ShowSidebar),
                                onmousedown: keep_click,
                                onclick: move |_| sidebar.set(true),
                                Symbol { icon: Icon::Sidebar }
                            }
                        }
                        h1 { {t.text(current.title())} }
                        if current == Section::Settings {
                            button {
                                class: "icon-button",
                                title: t.text(Text::CloseSettings),
                                onmousedown: keep_click,
                                onclick: move |_| toggle_settings(),
                                "✕"
                            }
                        }
                        button {
                            id: "theme-toggle",
                            class: "icon-button theme-toggle",
                            title: t.text(Text::ToggleTheme),
                            aria_label: t.text(Text::ToggleTheme),
                            onmousedown: keep_click,
                            onclick: move |_| {
                                spawn(async move {
                                    let Ok(code) = document::eval(TOGGLE_THEME_SCRIPT).join::<String>().await else {
                                        return;
                                    };
                                    // The page already shows it; this only remembers it.
                                    if let Err(message) = change(preferences, |s| s.theme = Some(theme_from_code(&code))) {
                                        // Not saved: back to the theme in effect, and say why.
                                        apply_theme(preferences.peek().theme);
                                        settings_problem.set(Some(message));
                                    }
                                });
                            },
                            Symbol { icon: Icon::Contrast }
                        }
                        button {
                            class: "lock",
                            onmousedown: keep_click,
                            onclick: move |_| session.set(None),
                            Symbol { icon: Icon::Lock }
                            span { {t.text(Text::Lock)} }
                        }
                    }
                    div { class: "{stage}",
                    div { class: "content",
                        Banners {}
                        // Monitors live in the fleet: switching sections keeps them.
                        if current == Section::Overview {
                            Overview {
                                on_open: move |id| {
                                    open_server.set(Some(id));
                                    section.set(Section::Servers);
                                },
                            }
                        } else if current == Section::Servers {
                            ServerList {}
                        } else if current == Section::Keys {
                            KeyList {}
                        } else if current == Section::Forwards {
                            ForwardsPage {}
                        } else if current == Section::Listener {
                            ListenerPage {}
                        } else if current == Section::Playbooks {
                            PlaybooksPage { on_hide: move |_| section.set(Section::Overview) }
                        } else {
                            SettingsPage {}
                        }
                    }
                    TerminalPanel {}
                    }
                }
            } else {
                div { class: "workspace",
                    header { class: "pagebar no-sidebar", onmousedown: move |_| dioxus::desktop::window().drag(),
                        h1 { "Vantly" }
                    }
                    LockScreen { on_unlock: move |_| record() }
                }
            }
        }
    }
}
