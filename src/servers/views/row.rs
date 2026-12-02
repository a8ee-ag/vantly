//! One row of the server list: grip, name, live numbers and actions, and
//! the confirmation for deleting it. The address stays on the server page:
//! the list is shown on screen shares.

use crate::{
    desktop::symbol::{Icon, Symbol},
    i18n::{Message, Text, use_language},
    metrics::{ServerMetrics, views::MetricsStrip},
    servers::Server,
};
use dioxus::prelude::*;

#[component]
pub(super) fn ServerRow(
    server: Server,
    /// Saving is off (damaged file): no reorder, edit or delete.
    writable: bool,
    /// Order is the whole list's: no dragging inside search results.
    searching: bool,
    key_problem: Option<Text>,
    metrics: Option<ServerMetrics>,
    on_drag: EventHandler<(String, f64)>,
    on_open: EventHandler<String>,
    on_check: EventHandler<Server>,
    on_edit: EventHandler<Server>,
    on_delete: EventHandler<Server>,
) -> Element {
    let t = use_language();
    rsx! {
    li {
        "data-id": "{server.id}",
        class: if server.production { "server production" } else { "server" },
        button {
                class: "icon-button grip",
                // Order is the whole list's: no dragging inside search results.
                title: if searching { t.text(Text::ClearSearchToReorder) } else { t.text(Text::DragToReorder) },
                disabled: !writable || searching,
                onmousedown: {
                    let id = server.id.clone();
                    move |event: MouseEvent| {
                        event.prevent_default();
                        on_drag.call((id.clone(), event.client_coordinates().y));
                    }
                },
                Symbol { icon: Icon::Grip }
        }
        div {
            class: "server-main",
            title: t.text(Text::Open),
            onclick: {
                let id = server.id.clone();
                move |_| on_open.call(id.clone())
            },
            span { class: "server-name", "{server.name}" }
            if server.production {
                span { class: "badge prod", {t.text(Text::ProdBadge)} }
            }
            // Address, port and user stay on the server page: the list is shown on screen shares.
            if let Some(problem) = key_problem {
                span { class: "small notice", {t.text(problem)} }
            }
            MetricsStrip { metrics }
        }
        div { class: "server-actions",
            button {
                onclick: {
                    let server = server.clone();
                    move |_| on_check.call(server.clone())
                },
                {t.text(Text::Check)}
            }
            button {
                disabled: !writable,
                onclick: {
                    let server = server.clone();
                    move |_| on_edit.call(server.clone())
                },
                {t.text(Text::Edit)}
            }
            button {
                class: "danger",
                disabled: !writable,
                onclick: {
                    let server = server.clone();
                    move |_| on_delete.call(server.clone())
                },
                {t.text(Text::Delete)}
            }
        }
    }
    }
}

#[component]
pub(super) fn DeleteDialog(
    name: String,
    on_confirm: EventHandler<()>,
    on_cancel: EventHandler<()>,
) -> Element {
    let t = use_language();
    rsx! {
        div { class: "overlay",
            div { class: "dialog",
                h3 { {t.render(&Message::from(Text::DeleteServerTitle).with("name", name.as_str()))} }
                p { {t.text(Text::DeleteServerBody)} }
                div { class: "dialog-actions",
                    button { onclick: move |_| on_cancel.call(()), {t.text(Text::Cancel)} }
                    button { class: "danger", onclick: move |_| on_confirm.call(()), {t.text(Text::Delete)} }
                }
            }
        }
    }
}
