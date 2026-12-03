//! Small bundled line icons.

use dioxus::prelude::*;

#[derive(Clone, Copy, PartialEq)]
pub enum Icon {
    Overview,
    Server,
    Key,
    Terminal,
    Settings,
    Sidebar,
    Lock,
    DockBottom,
    DockRight,
    Expand,
    Hide,
    Show,
    Grip,
    Forward,
    /// Waves around a point: the listener.
    Listen,
    /// A page with lines: playbooks.
    Playbook,
    /// A triangle with an exclamation mark.
    Warning,
    /// A circle, half filled: the theme switch.
    Contrast,
}

#[component]
pub fn Symbol(icon: Icon) -> Element {
    let path = match icon {
        Icon::Overview => "M3.5 17a9 9 0 1 1 17 0M12 13l4-4M12 13h.01",
        Icon::Server => "M4 4h16v6H4V4Zm0 10h16v6H4v-6ZM8 7h.01M8 17h.01",
        Icon::Key => "M16 3a5 5 0 1 1-3 9l-3 3H7v3H4v3H2v-3l9-10a5 5 0 0 1 5-5Zm1 3h.01",
        Icon::Terminal => {
            "M4 4h16a1 1 0 0 1 1 1v14a1 1 0 0 1-1 1H4a1 1 0 0 1-1-1V5a1 1 0 0 1 1-1Zm3 5 3 3-3 3m5 0h5"
        }
        Icon::Settings => {
            "M19.4 10.1 21.9 10.5 21.9 13.5 19.4 13.9 18.5 15.9 20.1 17.9 17.9 20.1 15.9 18.5 13.9 19.4 13.5 21.9 10.5 21.9 10.1 19.4 8.1 18.5 6.1 20.1 3.9 17.9 5.5 15.9 4.6 13.9 2.1 13.5 2.1 10.5 4.6 10.1 5.5 8.1 3.9 6.1 6.1 3.9 8.1 5.5 10.1 4.6 10.5 2.1 13.5 2.1 13.9 4.6 15.9 5.5 17.9 3.9 20.1 6.1 18.5 8.1ZM15 12a3 3 0 1 1-6 0 3 3 0 0 1 6 0Z"
        }
        Icon::Sidebar => {
            "M4 4h16a1 1 0 0 1 1 1v14a1 1 0 0 1-1 1H4a1 1 0 0 1-1-1V5a1 1 0 0 1 1-1Zm5 0v16"
        }
        Icon::Lock => {
            "M7 10V7a5 5 0 0 1 10 0v3M6 10h12a2 2 0 0 1 2 2v8a2 2 0 0 1-2 2H6a2 2 0 0 1-2-2v-8a2 2 0 0 1 2-2Z"
        }
        Icon::DockBottom => {
            "M4 4h16a1 1 0 0 1 1 1v14a1 1 0 0 1-1 1H4a1 1 0 0 1-1-1V5a1 1 0 0 1 1-1Zm-1 11h18"
        }
        Icon::DockRight => {
            "M4 4h16a1 1 0 0 1 1 1v14a1 1 0 0 1-1 1H4a1 1 0 0 1-1-1V5a1 1 0 0 1 1-1Zm11 0v16"
        }
        Icon::Expand => "M4 9V4h5m6 0h5v5m0 6v5h-5m-6 0H4v-5",
        Icon::Hide => "m6 9 6 6 6-6",
        Icon::Show => "m6 15 6-6 6 6",
        Icon::Grip => "M5 8h14M5 12h14M5 16h14",
        Icon::Forward => "M4 8h14m-3-3 3 3-3 3M20 16H6m3-3-3 3 3 3",
        Icon::Playbook => "M6 3h9l4 4v14H6V3Zm9 0v4h4M9 11h7M9 15h7M9 19h4",
        Icon::Listen => {
            "M12 12h.01M8.5 8.5a5 5 0 0 0 0 7m7-7a5 5 0 0 1 0 7M5.6 5.6a9 9 0 0 0 0 12.8m12.8-12.8a9 9 0 0 1 0 12.8"
        }
        Icon::Warning => "M12 4 2.5 20h19L12 4Zm0 6v5m0 2.5h.01",
        Icon::Contrast => "M12 3a9 9 0 1 1 0 18 9 9 0 0 1 0-18Z",
    };
    // Filled part, for icons that need one.
    let solid = match icon {
        Icon::Contrast => Some("M12 3a9 9 0 0 1 0 18Z"),
        _ => None,
    };
    rsx! {
        svg {
            class: "symbol",
            view_box: "0 0 24 24",
            fill: "none",
            stroke: "currentColor",
            stroke_width: "1.7",
            stroke_linecap: "round",
            stroke_linejoin: "round",
            "aria-hidden": "true",
            path { d: path }
            if let Some(solid) = solid {
                path { d: solid, fill: "currentColor", stroke: "none" }
            }
        }
    }
}
