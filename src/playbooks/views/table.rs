//! Servers × tasks: one row per server, one column per task, a mark in each
//! cell; a click opens the cell below. The last column is the recap.

use crate::{
    i18n::{Text, use_language},
    playbooks::runs::{RunState, Runs},
};
use dioxus::prelude::*;
use vantly_core::ansible::Status;

fn mark(status: Status) -> (&'static str, &'static str) {
    match status {
        Status::Ok => ("✓", "ok"),
        Status::Changed => ("●", "changed"),
        Status::Failed => ("✗", "failed"),
        Status::Skipped => ("—", "skipped"),
        Status::Unreachable => ("⚠", "failed"),
    }
}

/// One server's line: its alias, name, `(task, mark, class)` per column and
/// its recap.
struct Row {
    alias: String,
    name: String,
    cells: Vec<(String, &'static str, &'static str)>,
    recap: String,
}

#[component]
pub(super) fn RunTable(id: u64, mut selected: Signal<Option<(String, String)>>) -> Element {
    let t = use_language();
    let runs: Runs = use_context();
    let list = runs.list.read();
    let Some(view) = list.iter().find(|r| r.id == id) else {
        return rsx! {};
    };
    let running = matches!(view.state, RunState::Running);
    let tasks = view.tasks.clone();
    let rows: Vec<Row> = view
        .hosts
        .iter()
        .filter_map(|host| {
            let alias = host.alias.clone()?;
            let cells = tasks
                .iter()
                .map(
                    |(task, _)| match view.cells.get(&(task.clone(), alias.clone())) {
                        Some(result) => {
                            let (symbol, class) = mark(result.status);
                            (task.clone(), symbol, class)
                        }
                        None if running && view.current_task.as_ref() == Some(task) => {
                            (task.clone(), "⏳", "pending")
                        }
                        None => (task.clone(), "", "empty"),
                    },
                )
                .collect();
            let recap = view
                .recap
                .iter()
                .find(|(h, _)| *h == alias)
                .map(|(_, r)| {
                    format!(
                        "ok {} · changed {} · failed {} · skipped {} · unreachable {}",
                        r.ok, r.changed, r.failed, r.skipped, r.unreachable
                    )
                })
                .unwrap_or_default();
            Some(Row {
                alias,
                name: host.name.clone(),
                cells,
                recap,
            })
        })
        .collect();
    let chosen = selected.read().clone();
    drop(list);

    if tasks.is_empty() {
        return rsx! { p { class: "muted small", {t.text(Text::RunNoTasksYet)} } };
    }
    rsx! {
        div { class: "run-table",
            table {
                thead {
                    tr {
                        th { {t.text(Text::Server)} }
                        for (task, name) in tasks.iter() {
                            th { key: "{task}", title: "{name}", "{name}" }
                        }
                        th { {t.text(Text::RunRecap)} }
                    }
                }
                tbody {
                    for Row { alias, name, cells, recap } in rows {
                        tr { key: "{alias}",
                            th { title: "{alias}", "{name}" }
                            for (task, symbol, class) in cells {
                                td {
                                    key: "{task}",
                                    class: if chosen.as_ref() == Some(&(task.clone(), alias.clone())) { "{class} chosen" } else { "{class}" },
                                    onclick: { let (task, alias) = (task.clone(), alias.clone()); move |_| selected.set(Some((task.clone(), alias.clone()))) },
                                    "{symbol}"
                                }
                            }
                            td { class: "recap", "{recap}" }
                        }
                    }
                }
            }
        }
    }
}
