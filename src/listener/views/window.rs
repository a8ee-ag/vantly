//! The byte window: the pieces table, the hex dump with the inspector, the
//! protocol guess and the export bar. "Pieces" shows one piece at a time,
//! "Stream" the whole conversation; the choice is remembered.

use super::{
    buffer::{MAX_SELECTED, Selection, newest, piece_at, protocol, shown, slice},
    chunks::ChunkTable,
    dump::Dump,
    export::Export,
    inspector::Inspector,
    labels::protocol_name,
};
use crate::{
    desktop::SettingsProblem,
    i18n::{Message, Text, use_language},
    listener::manager::Listeners,
    settings::{ByteView, Settings, views::change},
};
use dioxus::prelude::*;
use std::collections::HashSet;

/// Bytes the inspector reads from the cursor (the widest field is 8).
const READING: usize = 8;

#[component]
pub(super) fn ByteWindow(id: u64) -> Element {
    let t = use_language();
    let listeners: Listeners = use_context();
    let settings: Signal<Settings> = use_context();
    let SettingsProblem(mut problem) = use_context();
    // `None` follows the newest piece as data comes in.
    let mut picked = use_signal(|| None::<u64>);
    let mut page = use_signal(|| None::<usize>);
    let mut selection = use_signal(|| None::<Selection>);
    let dragging = use_signal(|| false);
    let marked = use_signal(HashSet::<u64>::new);
    let view = settings.read().byte_view;
    let inspector = settings.read().byte_inspector();

    let tabs = listeners.tabs.read();
    let Some(tab) = tabs.iter().find(|tab| tab.id == id) else {
        return rsx! {};
    };
    let talk = &tab.talk;
    let piece = (*picked.read())
        .filter(|id| talk.get(*id).is_some())
        .or_else(|| newest(talk));
    let shown = shown(talk, view, piece, *page.read());
    let current = selection
        .read()
        .filter(|s| s.source == shown.source && s.anchor.max(s.head) < shown.total);
    let (cursor, at_cursor, selected) = match current {
        Some(s) => {
            let (first, last) = s.range();
            let bytes = |from, len| {
                slice(talk, shown.source, from, len)
                    .into_iter()
                    .map(|(b, _)| b)
                    .collect::<Vec<u8>>()
            };
            let selected = if last > first {
                bytes(first, (last - first + 1).min(MAX_SELECTED))
            } else {
                Vec::new()
            };
            (Some(s.head), bytes(s.head, READING), selected)
        }
        None => (None, Vec::new(), Vec::new()),
    };
    let found = match view {
        ByteView::Chunks => protocol(talk, piece),
        ByteView::Stream => protocol(talk, piece_at(talk, cursor.unwrap_or(0))),
    };
    let first_shown = shown.base + 1;
    let last_shown = shown.base + shown.bytes.len();
    drop(tabs);

    let mut set_view = move |next: ByteView| {
        if let Err(message) = change(settings, |s| s.byte_view = next) {
            problem.set(Some(message));
        }
        page.set(None);
    };

    rsx! {
        div { class: "byte-toolbar",
            div { class: "segmented",
                button { class: if view == ByteView::Chunks { "active" } else { "" }, onclick: move |_| set_view(ByteView::Chunks), {t.text(Text::ListenerViewChunks)} }
                button { class: if view == ByteView::Stream { "active" } else { "" }, onclick: move |_| set_view(ByteView::Stream), {t.text(Text::ListenerViewStream)} }
            }
            button {
                class: if inspector { "active" } else { "" },
                onclick: move |_| {
                    if let Err(message) = change(settings, |s| s.byte_inspector = Some(!inspector)) {
                        problem.set(Some(message));
                    }
                },
                {t.text(Text::ListenerInspector)}
            }
            if view == ByteView::Chunks && picked.read().is_some() {
                button { onclick: move |_| { picked.set(None); page.set(None); }, {t.text(Text::ListenerFollow)} }
            }
            Export { id, marked }
        }
        if view == ByteView::Chunks {
            ChunkTable {
                id,
                current: piece,
                marked,
                on_pick: move |entry| {
                    picked.set(Some(entry));
                    page.set(None);
                    selection.set(None);
                },
            }
        }
        if let Some(name) = found {
            p { class: "protocol small", {t.text(protocol_name(name))} }
        }
        div { class: if inspector { "byte-window with-inspector" } else { "byte-window" },
            div { class: "byte-main",
                if shown.pages > 1 {
                    div { class: "pager small",
                        button { disabled: shown.page == 0, onclick: move |_| page.set(Some(shown.page - 1)), "←" }
                        span {
                            {t.render(&Message::from(Text::ListenerRange).with("from", first_shown).with("to", last_shown).with("total", shown.total))}
                        }
                        button { disabled: shown.page + 1 >= shown.pages, onclick: move |_| page.set(Some(shown.page + 1)), "→" }
                    }
                }
                if shown.bytes.is_empty() {
                    p { class: "muted small", {t.text(Text::ListenerNoBytes)} }
                } else {
                    Dump { bytes: shown.bytes.clone(), base: shown.base, source: shown.source, selection, dragging }
                }
            }
            if inspector {
                Inspector { cursor, at_cursor, selected }
            }
        }
    }
}
