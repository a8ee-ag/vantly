//! What the editor needs from Rust besides the text: the installed modules
//! and their parameters (from `ansible-doc`, off the UI thread), and its
//! search prompts in the interface language.

use super::{
    page::Shelf,
    script::{Hint, ToEditor},
};
use crate::i18n::{Language, Text};
use dioxus::prelude::*;
use std::collections::HashMap;
use tokio::sync::mpsc;
use vantly_core::ansible::{find_ansible, modules, parameters};
use vantly_platform::blocking;

/// CodeMirror's search and jump prompts in the interface language.
pub(super) fn phrases(t: Language) -> HashMap<&'static str, String> {
    [
        ("Search:", Text::EditorSearch),
        (
            "(Use /re/ syntax for regexp search)",
            Text::EditorSearchHint,
        ),
        ("Replace:", Text::EditorReplace),
        ("With:", Text::EditorWith),
        ("Replace all:", Text::EditorReplaceAll),
        ("Replace?", Text::EditorReplaceOne),
        ("Yes", Text::EditorYes),
        ("No", Text::EditorNo),
        ("All", Text::EditorAll),
        ("Stop", Text::EditorStop),
        ("Jump to line:", Text::EditorJump),
        ("(Use line:column or scroll% syntax)", Text::EditorJumpHint),
    ]
    .into_iter()
    .map(|(english, key)| (english, t.text(key).to_owned()))
    .collect()
}

/// The installed modules, once per visit to the section.
pub(super) fn load_modules(mut shelf: Shelf, outbox: mpsc::UnboundedSender<ToEditor>) {
    if let Some(list) = shelf.modules.peek().clone() {
        let _ = outbox.send(ToEditor::Modules { list });
        return;
    }
    spawn(async move {
        let found = blocking(|| find_ansible().and_then(|ansible| modules(&ansible).ok()))
            .await
            .flatten();
        if let Some(found) = found {
            let list: Vec<(String, String)> =
                found.into_iter().map(|m| (m.name, m.description)).collect();
            shelf.modules.set(Some(list.clone()));
            let _ = outbox.send(ToEditor::Modules { list });
        }
    });
}

pub(super) fn load_params(module: String, outbox: mpsc::UnboundedSender<ToEditor>) {
    spawn(async move {
        let asked = module.clone();
        let found =
            blocking(move || find_ansible().and_then(|ansible| parameters(&ansible, &asked).ok()))
                .await
                .flatten()
                .unwrap_or_default();
        let list = found.iter().map(Hint::from).collect();
        let _ = outbox.send(ToEditor::Params { module, list });
    });
}
