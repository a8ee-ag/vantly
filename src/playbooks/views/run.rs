//! One run on screen: its state and controls, the server check, then the
//! table of servers × tasks (or the log), and the export.

use super::{detail::CellDetail, table::RunTable};
use crate::{
    i18n::{Message, Text, use_language},
    playbooks::runs::{HostState, RunState, Runs},
};
use dioxus::prelude::*;
use std::os::unix::fs::OpenOptionsExt;
use vantly_platform::blocking;

#[derive(Clone, Copy, PartialEq)]
enum Tab {
    Table,
    Log,
}

fn write_private(path: &std::path::Path, text: &str) -> std::io::Result<()> {
    use std::io::Write;
    let mut file = std::fs::OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(true)
        .mode(0o600)
        .open(path)?;
    file.write_all(text.as_bytes())
}

#[component]
pub(super) fn RunScreen(id: u64, on_back: EventHandler<()>) -> Element {
    let t = use_language();
    let runs: Runs = use_context();
    let mut tab = use_signal(|| Tab::Table);
    let selected = use_signal(|| None::<(String, String)>);
    let mut saved = use_signal(|| None::<(bool, Message)>);
    let list = runs.list.read();
    let Some(view) = list.iter().find(|r| r.id == id) else {
        return rsx! {};
    };
    let (playbook, check, hosts) = (view.playbook.clone(), view.check, view.hosts.clone());
    let finished = matches!(view.state, RunState::Finished(_));
    let (class, state) = match &view.state {
        RunState::Checking => ("muted", t.text(Text::RunChecking).to_owned()),
        RunState::Running => ("live", t.text(Text::RunRunning).to_owned()),
        RunState::Finished(Ok(0)) => ("live", t.text(Text::RunDone).to_owned()),
        RunState::Finished(Ok(code)) => (
            "error",
            t.render(&Message::from(Text::RunDoneWithErrors).with("code", code.to_string())),
        ),
        RunState::Finished(Err(message)) => ("error", t.render(message)),
    };
    let log = view.log.join("\n");
    drop(list);
    let show_hosts = hosts.iter().any(|h| !matches!(h.state, HostState::Ready))
        || !finished && hosts.iter().any(|h| h.alias.is_none());

    let export = {
        let (log, playbook) = (log.clone(), playbook.clone());
        move |_| {
            let (log, name) = (
                log.clone(),
                format!(
                    "vantly-run-{}.txt",
                    playbook
                        .chars()
                        .map(|c| if c.is_ascii_alphanumeric() { c } else { '-' })
                        .collect::<String>()
                ),
            );
            spawn(async move {
                let Some(handle) = rfd::AsyncFileDialog::new()
                    .set_file_name(&name)
                    .save_file()
                    .await
                else {
                    return;
                };
                let path = handle.path().to_path_buf();
                let shown = path.display().to_string();
                saved.set(Some(
                    match blocking(move || write_private(&path, &log)).await {
                        Some(Ok(())) => (
                            true,
                            Message::from(Text::ListenerExported).with("path", shown),
                        ),
                        Some(Err(e)) => (
                            false,
                            Message::from(Text::ListenerExportFailed).with("reason", e.to_string()),
                        ),
                        None => (false, Text::OperationInterrupted.into()),
                    },
                ));
            });
        }
    };

    rsx! {
        section { class: "servers run-screen",
            div { class: "editor-head",
                button { onclick: move |_| on_back.call(()), "← " {t.text(Text::PlaybooksBack)} }
                h2 { class: "run-title", "{playbook}" }
                span { class: if check { "badge" } else { "badge prod" }, if check { {t.text(Text::RunCheckBadge)} } else { {t.text(Text::RunRealBadge)} } }
                span { class: "small {class}", role: "status", "{state}" }
                div { class: "server-actions",
                    if !finished {
                        button { class: "danger", onclick: move |_| runs.stop(id), {t.text(Text::ListenerStop)} }
                    } else {
                        button { onclick: move |_| { runs.close(id); on_back.call(()); }, {t.text(Text::RunForget)} }
                    }
                    button { onclick: export, {t.text(Text::RunExport)} }
                }
            }
            if let Some((ok, message)) = saved.read().as_ref() {
                p { class: if *ok { "muted small" } else { "error small" }, {t.render(message)} }
            }
            if show_hosts {
                ul { class: "run-hosts",
                    for host in hosts {
                        li { key: "{host.server_id}",
                            match &host.state {
                                HostState::Checking => rsx! { span { class: "muted", "⏳ {host.name}" } },
                                HostState::Ready => rsx! { span { class: "live", "✓ {host.name}" } },
                                HostState::Failed(message) => rsx! { span { class: "error", "✗ {host.name}: " {t.render(message)} } },
                            }
                        }
                    }
                }
            }
            div { class: "segmented run-tabs",
                button { class: if *tab.read() == Tab::Table { "active" } else { "" }, onclick: move |_| tab.set(Tab::Table), {t.text(Text::RunTable)} }
                button { class: if *tab.read() == Tab::Log { "active" } else { "" }, onclick: move |_| tab.set(Tab::Log), {t.text(Text::RunLog)} }
            }
            if *tab.read() == Tab::Table {
                RunTable { id, selected }
                CellDetail { id, selected }
            } else {
                pre { class: "run-log", "{log}" }
            }
        }
    }
}
