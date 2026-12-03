//! Import from `.yml` files or a folder, export of everything to a folder.
//! File work runs off the UI thread.

use super::page::Shelf;
use crate::{
    i18n::{Language, Message, Text, use_language},
    playbooks::{Playbook, export_all, import_dir, import_file, unique_name},
    servers::new_id,
};
use dioxus::prelude::*;
use std::time::{SystemTime, UNIX_EPOCH};
use vantly_platform::blocking;

pub(super) fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

/// Adds imported playbooks under names that do not hide existing ones.
fn add(shelf: Shelf, found: Vec<(String, String)>, skipped: Vec<String>) -> (bool, Message) {
    let mut next = shelf.list.peek().clone();
    let count = found.len();
    for (name, text) in found {
        let name = unique_name(&next, &name);
        next.push(Playbook {
            id: new_id(),
            name,
            text,
            updated: now(),
        });
    }
    if let Err(message) = shelf.save(next) {
        return (false, message);
    }
    let mut message = Message::from(Text::PlaybooksImported).with("count", count);
    if !skipped.is_empty() {
        message = Message::from(Text::PlaybooksImportedSkipped)
            .with("count", count)
            .with("skipped", skipped.join("; "));
    }
    (true, message)
}

/// Asks for a folder and writes every playbook there.
pub(super) fn export_to_folder(
    shelf: Shelf,
    t: Language,
    mut notice: Signal<Option<(bool, Message)>>,
) {
    spawn(async move {
        let Some(handle) = rfd::AsyncFileDialog::new()
            .set_title(t.text(Text::PlaybooksExportAll))
            .pick_folder()
            .await
        else {
            return;
        };
        let dir = handle.path().to_path_buf();
        let shown = dir.display().to_string();
        let list = shelf.list.peek().clone();
        notice.set(Some(
            match blocking(move || export_all(&list, &dir)).await {
                Some(Ok(written)) => (
                    true,
                    Message::from(Text::PlaybooksExported)
                        .with("count", written.len())
                        .with("path", shown),
                ),
                Some(Err(error)) => (false, error.into()),
                None => (false, Text::OperationInterrupted.into()),
            },
        ));
    });
}

#[component]
pub(super) fn Transfer(notice: Signal<Option<(bool, Message)>>, writable: bool) -> Element {
    let t = use_language();
    let shelf: Shelf = use_context();
    let mut notice = notice;

    let import_files = move |_| {
        spawn(async move {
            let Some(handles) = rfd::AsyncFileDialog::new()
                .set_title(t.text(Text::PlaybooksImportFiles))
                .add_filter("YAML", &["yml", "yaml"])
                .pick_files()
                .await
            else {
                return;
            };
            let paths: Vec<_> = handles.iter().map(|h| h.path().to_path_buf()).collect();
            let read = blocking(move || {
                let (mut good, mut bad) = (Vec::new(), Vec::new());
                for path in paths {
                    let file = path
                        .file_name()
                        .map(|n| n.to_string_lossy().into_owned())
                        .unwrap_or_default();
                    match import_file(&path) {
                        Ok(playbook) => good.push(playbook),
                        Err(error) => bad.push((file, error)),
                    }
                }
                (good, bad)
            })
            .await;
            if let Some((good, bad)) = read {
                let skipped = bad
                    .iter()
                    .map(|(f, e)| format!("{f}: {}", t.render(&Message::from(e))))
                    .collect();
                notice.set(Some(add(shelf, good, skipped)));
            }
        });
    };
    let import_folder = move |_| {
        spawn(async move {
            let Some(handle) = rfd::AsyncFileDialog::new()
                .set_title(t.text(Text::PlaybooksImportFolder))
                .pick_folder()
                .await
            else {
                return;
            };
            let dir = handle.path().to_path_buf();
            match blocking(move || import_dir(&dir)).await {
                Some(Ok((good, bad))) => {
                    let skipped = bad
                        .iter()
                        .map(|(f, e)| format!("{f}: {}", t.render(&Message::from(e))))
                        .collect();
                    notice.set(Some(add(shelf, good, skipped)));
                }
                Some(Err(error)) => notice.set(Some((false, error.into()))),
                None => notice.set(Some((false, Text::OperationInterrupted.into()))),
            }
        });
    };
    let export = move |_| export_to_folder(shelf, t, notice);

    rsx! {
        button { disabled: !writable, onclick: import_files, {t.text(Text::PlaybooksImportFiles)} }
        button { disabled: !writable, onclick: import_folder, {t.text(Text::PlaybooksImportFolder)} }
        button { disabled: shelf.list.read().is_empty(), onclick: export, {t.text(Text::PlaybooksExportAll)} }
    }
}
