//! The overview screen: summary cards and the "needs attention" list.

use super::{
    art::{OverviewPicture, units},
    counts, issues,
};
use crate::{
    desktop::Session,
    i18n::{Message, Text, use_language},
    keys::{KeyEntry, library_file},
    metrics::Status,
    servers::fleet::Fleet,
    settings::{OverviewArt, Settings},
};
use dioxus::prelude::*;
use std::rc::Rc;

/// Key ids in the library. `Err` when `keys.json` cannot be read: then no
/// key is known to be gone, and the overview says so instead of warning
/// "key deleted" for every server. A missing file is an empty library.
fn key_ids(session: Session) -> Result<Vec<String>, Message> {
    let session = session.peek();
    let key = session.as_ref().ok_or(Message::from(Text::AppLocked))?;
    let file = library_file(key).ok_or(Message::from(Text::NoDataFolder))?;
    let entries = file.load::<KeyEntry>().map_err(|e| Message::from(&e))?;
    Ok(entries.into_iter().map(|key| key.id).collect())
}

/// `on_open` shows the server's page (in the Servers section).
#[component]
pub fn Overview(on_open: EventHandler<String>) -> Element {
    let t = use_language();
    let fleet: Fleet = use_context();
    let Fleet {
        servers,
        load_error,
        metrics,
        ..
    } = fleet;
    // Ids only; the key library holds no secrets on disk.
    let session: Session = use_context();
    let keys = use_hook(|| Rc::new(key_ids(session)));
    let settings = use_context::<Signal<Settings>>();
    let issues = use_memo({
        let keys = keys.clone();
        move || {
            issues(&servers.read(), &metrics.read(), |id| match keys.as_ref() {
                Ok(ids) => ids.iter().any(|k| k == id),
                Err(_) => true,
            })
        }
    });
    // Only what the picture draws, recomputed when the data changes; the
    // picture itself redraws only when this result differs.
    let picture = use_memo(move || {
        let (art, language) = {
            let settings = settings.read();
            (settings.overview_art, settings.language())
        };
        units(
            language,
            art,
            &servers.read(),
            &metrics.read(),
            &issues.read(),
        )
    });

    let list = servers.read();
    let board = metrics.read();
    let counts = counts(&list, &board);
    let issues = issues.read().clone();
    // Watched servers that have not answered yet: "all good" would be early.
    let checking = list
        .iter()
        .filter(|s| s.key_id.is_some())
        .filter(|s| {
            board
                .get(&s.id)
                .is_none_or(|m| m.status == Status::Connecting)
        })
        .count();
    let empty = list.is_empty();
    let art = settings.read().overview_art;
    drop((list, board));

    rsx! {
        section { class: "overview",
            div { class: "summary",
                div { class: "summary-card",
                    span { class: "muted", {t.text(Text::Total)} }
                    strong { span { class: "dot total" } "{counts.total}" }
                }
                div { class: "summary-card",
                    span { class: "muted", {t.text(Text::Online)} }
                    strong { span { class: "dot online" } "{counts.online}" }
                }
                div { class: "summary-card",
                    span { class: "muted", {t.text(Text::Offline)} }
                    strong { span { class: "dot offline" } "{counts.offline}" }
                }
            }
            if let Some(error) = load_error.read().as_ref() {
                p { class: "error", role: "alert", {t.render(error)} }
            }
            if let Err(error) = keys.as_ref() {
                p { class: "error", role: "alert",
                    {t.render(&Message::from(Text::OverviewKeysUnreadable).with("reason", error.clone()))}
                }
            }
            if art != OverviewArt::None && !empty {
                OverviewPicture { art, units: picture, on_open }
            }
            if empty {
                p { class: "empty", {t.text(Text::OverviewEmpty)} }
            } else {
                h2 { class: "attention-title", {t.text(Text::NeedsAttention)} }
                if issues.is_empty() {
                    if checking > 0 {
                        p { class: "all-good muted", {t.render(&Message::from(Text::ConnectingServers).with("count", checking))} }
                    } else {
                        p { class: "all-good", span { class: "dot online" } {t.text(Text::AllGood)} }
                    }
                } else {
                    ul { class: "attention",
                        for (index, issue) in issues.into_iter().enumerate() {
                            li { key: "{issue.server_id}-{index}",
                                button {
                                    class: "attention-item {issue.severity.class()}",
                                    title: t.text(Text::OpenServer),
                                    onclick: {
                                        let id = issue.server_id.clone();
                                        move |_| on_open.call(id.clone())
                                    },
                                    span { class: "dot {issue.severity.class()}" }
                                    span { class: "server-name", "{issue.server}" }
                                    span { class: "attention-text", {t.render(&issue.text)} }
                                }
                                if issue.retry {
                                    button {
                                        class: "attention-retry",
                                        onclick: {
                                            let id = issue.server_id.clone();
                                            move |_| fleet.retry(&id)
                                        },
                                        {t.text(Text::Retry)}
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
    }
}
