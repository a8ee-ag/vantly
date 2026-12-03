//! Choosing what to install, and watching it install.

use crate::{
    i18n::{Language, Message, Text, use_language},
    metrics::format::bytes,
    playbooks::{
        installer::{Installer, Phase},
        runs::Runs,
    },
};
use dioxus::prelude::*;
use std::collections::BTreeSet;
use vantly_core::ansible::own::{EXTENSIONS, Progress, base_size, extension_pieces};

/// Download sizes of files already there do not count.
fn to_download(chosen: &BTreeSet<String>, now: Option<&[String]>) -> u64 {
    let list: Vec<String> = chosen.iter().cloned().collect();
    let have = extension_pieces(now.unwrap_or_default());
    let pieces = extension_pieces(&list);
    let missing = pieces.iter().filter(|piece| !have.contains(piece));
    let base = if now.is_some() { 0 } else { base_size() };
    base + missing.map(|piece| piece.size).sum::<u64>()
}

fn describe(t: Language, progress: &Progress) -> Message {
    match progress {
        Progress::Downloading { name, done, total } => Message::from(Text::InstallDownloading)
            .with("name", *name)
            .with("done", bytes(t, *done as f64))
            .with("total", bytes(t, *total as f64)),
        Progress::Unpacking(name) => Message::from(Text::InstallUnpacking).with("name", *name),
        Progress::Trying | Progress::Finished(_) => Text::InstallTrying.into(),
    }
}

fn percent(progress: &Progress) -> u64 {
    match progress {
        Progress::Downloading { done, total, .. } => done * 100 / (*total).max(1),
        _ => 100,
    }
}

#[component]
pub fn InstallDialog(on_close: EventHandler<()>) -> Element {
    let t = use_language();
    let installer: Installer = use_context();
    let runs: Runs = use_context();
    // An outdated copy is replaced whole, as if there were none.
    let installed = installer.installed.read().clone();
    let changing = installed.is_some();
    let now = installed
        .as_ref()
        .filter(|copy| !copy.outdated())
        .map(|copy| copy.extensions.clone());
    let mut chosen = use_signal(|| {
        let had = installer.installed.peek().clone();
        BTreeSet::from_iter(had.map(|copy| copy.extensions).unwrap_or_default())
    });
    use_hook(|| installer.reset());
    let phase = installer.phase.read().clone();
    let size = to_download(&chosen.read(), now.as_deref());
    let same = now
        .as_ref()
        .is_some_and(|now| BTreeSet::from_iter(now.iter().cloned()) == *chosen.read());
    let runs_live = runs.live();
    let action = match (&now, changing) {
        (Some(_), _) => Text::InstallApply,
        (None, true) => Text::InstallUpdate,
        (None, false) => Text::InstallStart,
    };

    rsx! {
        div { class: "overlay",
            div { class: "dialog wide install",
                h3 { {t.text(if changing { Text::InstallChangeTitle } else { Text::InstallTitle })} }
                match phase {
                    Phase::Working(progress) => rsx! {
                        p { role: "status",
                            if let Some(progress) = progress.as_ref() {
                                {t.render(&describe(t, progress))}
                            } else {
                                "…"
                            }
                        }
                        div { class: "install-bar",
                            div { style: "width: {progress.as_ref().map_or(0, percent)}%" }
                        }
                        div { class: "dialog-actions",
                            button { onclick: move |_| installer.cancel(), {t.text(Text::Cancel)} }
                        }
                    },
                    Phase::Done => rsx! {
                        p { role: "status", {t.text(Text::InstallDone)} }
                        div { class: "dialog-actions",
                            button { class: "primary", onclick: move |_| on_close.call(()), {t.text(Text::Close)} }
                        }
                    },
                    Phase::Idle | Phase::Failed(_) => rsx! {
                        p { {t.text(Text::InstallBody)} }
                        if let Phase::Failed(message) = &phase {
                            p { class: "error", role: "alert", {t.render(message)} }
                        }
                        ul { class: "install-list",
                            li {
                                label {
                                    input { r#type: "checkbox", checked: true, disabled: true }
                                    span { class: "install-name",
                                        {t.text(Text::InstallBase)}
                                        span { class: "muted small", {t.text(Text::InstallBaseAbout)} }
                                    }
                                    span { class: "muted small", {bytes(t, base_size() as f64)} }
                                }
                            }
                            for extension in &EXTENSIONS {
                                li { key: "{extension.id}",
                                    label {
                                        input {
                                            r#type: "checkbox",
                                            checked: chosen.read().contains(extension.id),
                                            onchange: move |event| {
                                                let id = extension.id.to_owned();
                                                if event.checked() {
                                                    chosen.write().insert(id);
                                                } else {
                                                    chosen.write().remove(&id);
                                                }
                                            },
                                        }
                                        span { class: "install-name",
                                            "{extension.id}"
                                            span { class: "muted small",
                                                {t.text(extension.about)}
                                                if !extension.brings().is_empty() {
                                                    ", "
                                                    {t.render(&Message::from(Text::InstallBrings).with("names", extension.brings().join(", ")))}
                                                }
                                            }
                                        }
                                        span { class: "muted small", {bytes(t, extension.size() as f64)} }
                                    }
                                }
                            }
                        }
                        p { role: "status",
                            if size == 0 {
                                {t.text(Text::InstallNothing)}
                            } else {
                                {t.render(&Message::from(Text::InstallDownload).with("size", bytes(t, size as f64)))}
                            }
                        }
                        if runs_live {
                            p { class: "warning", {t.text(Text::InstallWaitRuns)} }
                        }
                        div { class: "dialog-actions",
                            button { onclick: move |_| on_close.call(()), {t.text(Text::Cancel)} }
                            button {
                                class: "primary",
                                disabled: same || runs_live,
                                onclick: move |_| installer.start(chosen.peek().iter().cloned().collect()),
                                {t.text(action)}
                            }
                        }
                    },
                }
            }
        }
    }
}
