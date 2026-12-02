//! The table of pieces: one row per event, newest last. A click shows a
//! piece in the dump; the box marks it for export.

use crate::{
    i18n::{Message, Text, use_language},
    listener::{Direction, Event, manager::Listeners, text_preview},
};
use dioxus::prelude::*;
use std::{collections::HashSet, time::SystemTime};

/// Rows on screen; exports still take everything.
const SHOWN: usize = 500;
/// Characters of a piece's start.
const PREVIEW: usize = 40;

/// `+12.345s` from when the port opened: the same in every language and
/// time zone.
pub(super) fn offset(at: SystemTime, opened: Option<SystemTime>) -> String {
    let since = opened
        .and_then(|start| at.duration_since(start).ok())
        .unwrap_or_default();
    format!("+{:.3}s", since.as_secs_f64())
}

struct Row {
    id: u64,
    at: String,
    class: &'static str,
    what: String,
    length: Option<usize>,
    start: String,
}

#[component]
pub(super) fn ChunkTable(
    id: u64,
    current: Option<u64>,
    mut marked: Signal<HashSet<u64>>,
    on_pick: EventHandler<u64>,
) -> Element {
    let t = use_language();
    let listeners: Listeners = use_context();
    let tabs = listeners.tabs.read();
    let Some(tab) = tabs.iter().find(|tab| tab.id == id) else {
        return rsx! {};
    };
    let total = tab.talk.len();
    let rows: Vec<Row> = tab
        .talk
        .entries()
        .skip(total.saturating_sub(SHOWN))
        .map(|entry| {
            let at = offset(entry.at, tab.opened);
            let (class, what, length, start) = match &entry.event {
                Event::Connected(peer) => {
                    let what =
                        Message::from(Text::ListenerConnected).with("peer", peer.to_string());
                    ("meta", t.render(&what), None, String::new())
                }
                Event::Disconnected => (
                    "meta",
                    t.text(Text::ListenerDisconnected).to_owned(),
                    None,
                    String::new(),
                ),
                Event::Data(direction, bytes) => {
                    let (class, key) = match direction {
                        Direction::In => ("in", Text::ListenerDirIn),
                        Direction::Out => ("out", Text::ListenerDirOut),
                    };
                    let start = text_preview(&bytes[..bytes.len().min(PREVIEW * 4)], PREVIEW);
                    (class, t.text(key).to_owned(), Some(bytes.len()), start)
                }
            };
            Row {
                id: entry.id,
                at,
                class,
                what,
                length,
                start,
            }
        })
        .collect();
    let cut = tab.talk.dropped().entries > 0 || total > SHOWN;
    drop(tabs);

    rsx! {
        div { class: "chunks",
            if cut {
                p { class: "muted small", {t.render(&Message::from(Text::ListenerEarlier).with("count", SHOWN))} }
            }
            if rows.is_empty() {
                p { class: "muted small", {t.text(Text::ListenerEmpty)} }
            }
            table {
                tbody {
                    for row in rows {
                        tr {
                            key: "{row.id}",
                            class: if current == Some(row.id) { "{row.class} chosen" } else { "{row.class}" },
                            onclick: move |_| {
                                if row.length.is_some() {
                                    on_pick.call(row.id);
                                }
                            },
                            td { class: "mark",
                                if row.length.is_some() {
                                    input {
                                        r#type: "checkbox",
                                        title: t.text(Text::ListenerMark),
                                        checked: marked.read().contains(&row.id),
                                        onclick: move |e| e.stop_propagation(),
                                        onchange: move |e| {
                                            if e.checked() {
                                                marked.write().insert(row.id);
                                            } else {
                                                marked.write().remove(&row.id);
                                            }
                                        },
                                    }
                                }
                            }
                            td { class: "num", "{row.id}" }
                            td { class: "at", "{row.at}" }
                            td { class: "what", "{row.what}" }
                            td { class: "len", if let Some(length) = row.length { "{length}" } }
                            td { class: "start", "{row.start}" }
                        }
                    }
                }
            }
        }
    }
}
