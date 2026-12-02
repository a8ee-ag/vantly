//! The editor in the page: CodeMirror with YAML, line numbers, search and
//! Ansible hints. The script is fixed text plus a JSON-encoded id; the
//! playbook, the module list and parameters travel only as JSON messages.
//!
//! Hints: in a key position the editor finds the parent key above the
//! cursor (the nearest line with less indent). Under `tasks` (and the other
//! task lists) it offers modules and task keywords; under a module, that
//! module's parameters (asked from Rust, which asks `ansible-doc`); at the
//! top, play keywords. After `key: ` it offers the parameter's choices.

use serde::{Deserialize, Serialize};
use vantly_core::ansible::{PLAY_KEYWORDS, Parameter, TASK_KEYWORDS};

#[derive(Debug, Deserialize)]
#[serde(tag = "type", rename_all = "lowercase")]
pub(super) enum FromEditor {
    /// The element is on the page; waiting for `Init`.
    Loaded,
    /// The first change since the last save.
    Changed,
    /// Parameters of a module, for hints.
    Params { module: String },
    /// Answer to `Get`, or Cmd+S.
    Text { text: String, save: bool },
}

#[derive(Serialize)]
pub(super) struct Hint {
    n: String,
    r: bool,
    c: Vec<String>,
    d: String,
}

impl From<&Parameter> for Hint {
    fn from(p: &Parameter) -> Self {
        let mut note = p.kind.clone();
        if let Some(default) = &p.default {
            note = format!("{note} = {default}");
        }
        if !p.description.is_empty() {
            note = format!("{note} · {}", p.description);
        }
        Self {
            n: p.name.clone(),
            r: p.required,
            c: p.choices.clone(),
            d: note,
        }
    }
}

#[derive(Serialize)]
#[serde(tag = "type", rename_all = "lowercase")]
pub(super) enum ToEditor {
    Init {
        text: String,
        phrases: std::collections::HashMap<&'static str, String>,
        play: Vec<&'static str>,
        task: Vec<&'static str>,
    },
    /// `[name, description]` of every installed module.
    Modules {
        list: Vec<(String, String)>,
    },
    Params {
        module: String,
        list: Vec<Hint>,
    },
    Get,
    Saved,
    /// Highlight a line (1-based) the syntax check named; 0 clears.
    Mark {
        line: usize,
    },
}

pub(super) fn init(
    text: String,
    phrases: std::collections::HashMap<&'static str, String>,
) -> ToEditor {
    ToEditor::Init {
        text,
        phrases,
        play: PLAY_KEYWORDS.to_vec(),
        task: TASK_KEYWORDS.to_vec(),
    }
}

pub(super) fn script(id: &str) -> String {
    let id = serde_json::to_string(id).unwrap_or_default();
    format!("const id = {id};\n{ENGINE}")
}

/// Ends one editor's script (see `ENGINE`).
pub(super) fn dispose(id: &str) -> String {
    let id = serde_json::to_string(id).unwrap_or_default();
    format!(
        "for (const stop of window.vantlyEditorStops?.[{id}] ?? []) stop(); window.vantlyEditorStops?.[{id}]?.clear();"
    )
}

/// The page script; plain JS in its own file.
const ENGINE: &str = include_str!("editor.js");
