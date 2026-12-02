//! One cell of the run table: the task on one server — its message, the
//! file changes of a check run as a line diff, and the whole result.

use crate::{
    i18n::{Text, use_language},
    playbooks::runs::Runs,
};
use dioxus::prelude::*;
use vantly_core::ansible::{Change, line_diff};

#[component]
pub(super) fn CellDetail(id: u64, selected: Signal<Option<(String, String)>>) -> Element {
    let t = use_language();
    let runs: Runs = use_context();
    let Some(key) = selected.read().clone() else {
        return rsx! { p { class: "muted small", {t.text(Text::RunPickCell)} } };
    };
    let list = runs.list.read();
    let Some(view) = list.iter().find(|r| r.id == id) else {
        return rsx! {};
    };
    let task = view
        .tasks
        .iter()
        .find(|(tid, _)| *tid == key.0)
        .map(|(_, name)| name.clone())
        .unwrap_or_default();
    let Some(result) = view.cells.get(&key).cloned() else {
        return rsx! { p { class: "muted small", {t.text(Text::RunNoResult)} } };
    };
    drop(list);
    let diffs: Vec<(String, Vec<(Change, String)>)> = result
        .diff
        .iter()
        .map(|d| {
            let lines = if d.prepared.is_empty() {
                line_diff(&d.before, &d.after)
            } else {
                d.prepared
                    .lines()
                    .map(|l| match l.chars().next() {
                        Some('+') if !l.starts_with("+++") => (Change::Added, l[1..].to_owned()),
                        Some('-') if !l.starts_with("---") => (Change::Removed, l[1..].to_owned()),
                        _ => (Change::Same, l.to_owned()),
                    })
                    .collect()
            };
            (d.header.clone(), lines)
        })
        .collect();

    rsx! {
        div { class: "cell-detail",
            h3 { "{task} · {result.host}" }
            if !result.message.is_empty() {
                pre { class: "run-message", "{result.message}" }
            }
            for (index, (header, lines)) in diffs.into_iter().enumerate() {
                div { key: "{index}", class: "run-diff",
                    if !header.is_empty() {
                        p { class: "muted small", "{header}" }
                    }
                    pre {
                        for (n, (change, line)) in lines.into_iter().enumerate() {
                            span {
                                key: "{n}",
                                class: match change { Change::Added => "added", Change::Removed => "removed", Change::Same => "" },
                                match change { Change::Added => "+ ", Change::Removed => "- ", Change::Same => "  " }
                                "{line}\n"
                            }
                        }
                    }
                }
            }
            details {
                summary { class: "muted small", {t.text(Text::RunWholeResult)} }
                pre { class: "run-message", "{result.detail}" }
            }
        }
    }
}
