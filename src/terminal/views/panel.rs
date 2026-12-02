use super::{
    Terminals,
    page::{dispose, focus, resize_script},
    view::TerminalView,
};
use crate::{
    desktop::{
        SettingsProblem,
        symbol::{Icon, Symbol},
    },
    i18n::{Text, use_language},
    servers::{Server, fleet::Fleet},
    settings::{Dock, Settings, views::change},
};
use dioxus::prelude::*;

#[component]
pub fn TerminalPanel() -> Element {
    let t = use_language();
    let mut tabs: Terminals = use_context();
    let settings: Signal<Settings> = use_context();
    let fleet: Fleet = use_context();
    // A size or dock that could not be saved shows in the settings banner.
    let SettingsProblem(mut problem) = use_context();
    let mut picking = use_signal(|| false);
    let layout = settings.read().terminal;
    // Collapsed to its tab bar at the bottom, not removed: open shells keep
    // their connections and stay in sight. Nothing open and hidden: gone.
    let hidden = tabs.read().hidden;
    if hidden && tabs.read().is_empty() {
        return rsx! {};
    }
    let active = tabs.read().active.clone();
    let open = tabs.read().open.clone();
    // Servers with a key, for "+"; read fresh so new ones show up.
    let choices: Vec<Server> = if *picking.read() {
        fleet
            .servers
            .read()
            .iter()
            .filter(|s| s.key_id.is_some())
            .cloned()
            .collect()
    } else {
        Vec::new()
    };

    rsx! {
        section {
            class: if hidden { "terminal-panel collapsed" } else { "terminal-panel" },
            // Both sizes every time: the renderer keeps style properties that
            // a new value leaves out, so a stale height or width would stick.
            style: match layout.dock {
                _ if hidden => "width: auto; height: auto".to_owned(),
                Dock::Bottom => format!("height: {}px; width: auto", layout.height),
                Dock::Right => format!("width: {}px; height: auto", layout.width),
                Dock::Full => "width: auto; height: auto".to_owned(),
            },
            if layout.dock != Dock::Full && !hidden {
                div {
                    class: if layout.dock == Dock::Bottom { "terminal-resizer row" } else { "terminal-resizer col" },
                    title: t.text(Text::DragToResize),
                    onmousedown: move |event: MouseEvent| {
                        event.prevent_default();
                        event.stop_propagation();
                        let vertical = layout.dock == Dock::Bottom;
                        spawn(async move {
                            let mut page = document::eval(&resize_script(vertical));
                            if let Ok(pixels) = page.recv::<u32>().await
                                && let Err(message) = change(settings, |s| s.terminal = s.terminal.resized(pixels))
                            {
                                problem.set(Some(message));
                            }
                        });
                    },
                }
            }
            div { class: "terminal-tabs",
                for server in open.iter().cloned() {
                    div {
                        key: "{server.id}",
                        class: if active.as_deref() == Some(server.id.as_str()) { "terminal-tab active" } else { "terminal-tab" },
                        onclick: {
                            let id = server.id.clone();
                            move |_| {
                                let mut all = tabs.write();
                                all.activate(&id);
                                all.hidden = false;
                                drop(all);
                                focus(&id);
                            }
                        },
                        if server.production {
                            span { class: "badge prod", {t.text(Text::ProdBadge)} }
                        }
                        span { "{server.name}" }
                        button {
                            class: "terminal-close",
                            title: t.text(Text::CloseTerminal),
                            onclick: {
                                let id = server.id.clone();
                                move |event: MouseEvent| {
                                    event.stop_propagation();
                                    dispose(&id);
                                    tabs.write().close(&id);
                                }
                            },
                            "×"
                        }
                    }
                }
                div { class: "terminal-add",
                    button {
                        class: if *picking.read() { "icon-button active" } else { "icon-button" },
                        title: t.text(Text::AnotherServerTerminal),
                        onclick: move |_| { let now = *picking.read(); picking.set(!now) },
                        "+"
                    }
                    if *picking.read() {
                        // A click anywhere else closes the menu.
                        div { class: "menu-backdrop", onclick: move |_| picking.set(false) }
                        div { class: "terminal-menu",
                            p { class: "menu-title", {t.text(Text::OpenTerminal)} }
                            if choices.is_empty() {
                                p { class: "menu-empty", {t.text(Text::NoServersWithKey)} }
                            }
                            for server in choices {
                                button {
                                    key: "{server.id}",
                                    class: "menu-item",
                                    onclick: {
                                        let server = server.clone();
                                        move |_| {
                                            picking.set(false);
                                            tabs.write().open(server.clone());
                                        }
                                    },
                                    Symbol { icon: Icon::Server }
                                    span { class: "menu-name", "{server.name}" }
                                    if open.iter().any(|s| s.id == server.id) {
                                        span { class: "menu-note", {t.text(Text::TabOpen)} }
                                    }
                                    if server.production {
                                        span { class: "badge prod", {t.text(Text::ProdBadge)} }
                                    }
                                }
                            }
                        }
                    }
                }
                div { class: "terminal-dock",
                    for (dock, icon, label) in [
                        (Dock::Bottom, Icon::DockBottom, t.text(Text::DockBottom)),
                        (Dock::Right, Icon::DockRight, t.text(Text::DockRight)),
                        (Dock::Full, Icon::Expand, t.text(Text::DockFull)),
                    ] {
                        button {
                            class: if layout.dock == dock { "icon-button active" } else { "icon-button" },
                            title: "{label}",
                            onclick: move |_| {
                                if let Err(message) = change(settings, |s| s.terminal.dock = dock) {
                                    problem.set(Some(message));
                                }
                            },
                            Symbol { icon }
                        }
                    }
                    button {
                        class: "icon-button",
                        title: if hidden { t.text(Text::ExpandPanel) } else { t.text(Text::CollapsePanel) },
                        onclick: move |_| tabs.write().toggle(),
                        Symbol { icon: if hidden { Icon::Show } else { Icon::Hide } }
                    }
                }
            }
            div { class: "terminal-body",
                if open.is_empty() {
                    p { class: "terminal-empty", {t.text(Text::TerminalEmpty)} }
                }
                for server in open {
                    TerminalView {
                        key: "{server.id}",
                        active: active.as_deref() == Some(server.id.as_str()),
                        server,
                    }
                }
            }
        }
    }
}
