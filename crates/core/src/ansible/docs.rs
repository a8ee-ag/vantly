//! What the installed Ansible knows about its modules, for hints in the
//! playbook editor: `ansible-doc` lists every module with a line about it,
//! and describes one module's parameters. Nothing is kept on disk; the hints
//! always match the Ansible on this Mac.

use serde_json::Value;
use std::{
    io::Read,
    path::{Path, PathBuf},
    process::{Command, Stdio},
    time::{Duration, Instant},
};
use vantly_i18n::{Message, Text};

const LIMIT: Duration = Duration::from_secs(30);
/// Characters of a parameter's description shown next to it.
const MAX_DESCRIPTION: usize = 160;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ModuleSummary {
    pub name: String,
    pub description: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Parameter {
    pub name: String,
    pub required: bool,
    /// `str`, `bool`, `list`…; empty when the module does not say.
    pub kind: String,
    pub choices: Vec<String>,
    pub default: Option<String>,
    pub description: String,
}

/// Words that start a play, and words a task may have besides its module.
pub const PLAY_KEYWORDS: [&str; 16] = [
    "name",
    "hosts",
    "become",
    "become_user",
    "gather_facts",
    "vars",
    "vars_files",
    "pre_tasks",
    "tasks",
    "post_tasks",
    "handlers",
    "roles",
    "serial",
    "strategy",
    "any_errors_fatal",
    "max_fail_percentage",
];
pub const TASK_KEYWORDS: [&str; 22] = [
    "name",
    "when",
    "loop",
    "loop_control",
    "register",
    "notify",
    "become",
    "become_user",
    "changed_when",
    "failed_when",
    "ignore_errors",
    "tags",
    "vars",
    "delegate_to",
    "run_once",
    "until",
    "retries",
    "delay",
    "no_log",
    "block",
    "rescue",
    "always",
];

/// `ansible-doc` sits next to `ansible-playbook`.
pub fn ansible_doc(ansible: &Path) -> PathBuf {
    ansible.with_file_name("ansible-doc")
}

/// A module name as `ansible-doc` takes it: never an option (`-x`).
pub fn valid_module(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 128
        && name.starts_with(|c: char| c.is_ascii_alphabetic())
        && name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '.')
}

fn run(doc: &Path, args: &[&str]) -> Result<String, Message> {
    let failed = |reason: String| Message::from(Text::AnsibleDocFailed).with("reason", reason);
    let path = doc.parent().map(Path::to_path_buf).unwrap_or_default();
    let mut command = Command::new(doc);
    command
        .args(args)
        .env_clear()
        .env(
            "PATH",
            std::env::join_paths([path, "/usr/bin".into(), "/bin".into()]).unwrap_or_default(),
        )
        .env("LANG", "en_US.UTF-8")
        .env("ANSIBLE_NOCOLOR", "True")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    if let Some(home) = std::env::var_os("HOME") {
        command.env("HOME", home);
    }
    let mut child = command.spawn().map_err(|e| failed(e.to_string()))?;
    // Read while it runs: the module list is larger than a pipe holds.
    let mut stdout = child
        .stdout
        .take()
        .ok_or_else(|| failed("no output".into()))?;
    let reader = std::thread::spawn(move || {
        let mut text = String::new();
        stdout.read_to_string(&mut text).map(|_| text)
    });
    let started = Instant::now();
    loop {
        match child.try_wait() {
            Ok(Some(_)) => break,
            Ok(None) if started.elapsed() < LIMIT => std::thread::sleep(Duration::from_millis(50)),
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(failed(format!("no answer in {} s", LIMIT.as_secs())));
            }
        }
    }
    reader
        .join()
        .map_err(|_| failed("reader stopped".into()))?
        .map_err(|e| failed(e.to_string()))
}

/// Every installed module with its short description, by name.
pub fn modules(ansible: &Path) -> Result<Vec<ModuleSummary>, Message> {
    let json = run(&ansible_doc(ansible), &["-t", "module", "--list", "--json"])?;
    Ok(parse_modules(&json))
}

/// One module's parameters; `Ok(empty)` for a module Ansible does not know.
pub fn parameters(ansible: &Path, module: &str) -> Result<Vec<Parameter>, Message> {
    if !valid_module(module) {
        return Ok(Vec::new());
    }
    let json = run(&ansible_doc(ansible), &["-t", "module", "-j", module])?;
    Ok(parse_parameters(&json, module))
}

pub fn parse_modules(json: &str) -> Vec<ModuleSummary> {
    let Ok(Value::Object(map)) = serde_json::from_str::<Value>(json) else {
        return Vec::new();
    };
    let mut list: Vec<ModuleSummary> = map
        .into_iter()
        .map(|(name, description)| ModuleSummary {
            description: plain(&text(&description)),
            name,
        })
        .collect();
    list.sort_by(|a, b| a.name.cmp(&b.name));
    list
}

pub fn parse_parameters(json: &str, module: &str) -> Vec<Parameter> {
    let Ok(value) = serde_json::from_str::<Value>(json) else {
        return Vec::new();
    };
    let Some(Value::Object(options)) = value
        .get(module)
        .and_then(|m| m.get("doc"))
        .and_then(|d| d.get("options"))
    else {
        return Vec::new();
    };
    let mut list: Vec<Parameter> = options
        .iter()
        .map(|(name, option)| Parameter {
            name: name.clone(),
            required: option.get("required") == Some(&Value::Bool(true)),
            kind: option
                .get("type")
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_owned(),
            choices: match option.get("choices") {
                Some(Value::Array(choices)) => choices.iter().map(scalar).collect(),
                _ => Vec::new(),
            },
            default: option.get("default").filter(|d| !d.is_null()).map(scalar),
            description: cut(plain(&text(
                option.get("description").unwrap_or(&Value::Null),
            ))),
        })
        .collect();
    // Required first, then by name.
    list.sort_by(|a, b| b.required.cmp(&a.required).then(a.name.cmp(&b.name)));
    list
}

fn scalar(value: &Value) -> String {
    match value {
        Value::String(s) => s.clone(),
        other => other.to_string(),
    }
}

/// A description that is a string or a list of sentences, as one string.
fn text(value: &Value) -> String {
    match value {
        Value::String(s) => s.clone(),
        Value::Array(parts) => parts.iter().map(scalar).collect::<Vec<_>>().join(" "),
        Value::Null => String::new(),
        other => other.to_string(),
    }
}

fn cut(text: String) -> String {
    match text.char_indices().nth(MAX_DESCRIPTION) {
        Some((index, _)) => format!("{}…", &text[..index]),
        None => text,
    }
}

/// Ansible's doc markup as plain text: `C(chattr)` → `chattr`,
/// `O(dest)` → `dest`, `L(text,url)` → `text`, `O(a=b)` → `a=b`.
pub fn plain(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(start) = rest.find('(') {
        let (head, tail) = rest.split_at(start);
        let marker = head
            .rfind(|c: char| !c.is_ascii_uppercase())
            .map_or(head, |i| &head[i + 1..]);
        let known = matches!(
            marker,
            "C" | "O" | "V" | "M" | "I" | "B" | "U" | "L" | "E" | "P" | "RV"
        );
        match (known, tail[1..].find(')')) {
            (true, Some(end)) => {
                out.push_str(&head[..head.len() - marker.len()]);
                let inner = &tail[1..1 + end];
                out.push_str(if marker == "L" {
                    inner.split(',').next().unwrap_or(inner)
                } else {
                    inner
                });
                rest = &tail[end + 2..];
            }
            _ => {
                out.push_str(head);
                out.push('(');
                rest = &tail[1..];
            }
        }
    }
    out.push_str(rest);
    out
}
