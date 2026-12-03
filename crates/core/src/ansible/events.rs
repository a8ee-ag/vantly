//! What a run reports, read from Ansible's `ansible.posix.jsonl` output:
//! one JSON object per line, named by its callback (`_event`).

use super::header::Masker;
use serde_json::Value;

/// Characters kept of a message; the full result is in `detail`.
const MAX_MESSAGE: usize = 2000;
/// Bytes kept of one result's JSON.
const MAX_DETAIL: usize = 64 * 1024;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Status {
    Ok,
    Changed,
    Failed,
    Skipped,
    Unreachable,
}

/// A file change from `--diff`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Diff {
    pub header: String,
    pub before: String,
    pub after: String,
    /// Some modules send a ready unified diff instead.
    pub prepared: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HostResult {
    pub host: String,
    pub status: Status,
    /// `msg`, else `stderr`, else `stdout`.
    pub message: String,
    pub diff: Vec<Diff>,
    /// The whole result, pretty JSON.
    pub detail: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Recap {
    pub ok: u64,
    pub changed: u64,
    pub failed: u64,
    pub skipped: u64,
    pub unreachable: u64,
    pub rescued: u64,
    pub ignored: u64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Event {
    Play {
        name: String,
    },
    Task {
        id: String,
        name: String,
    },
    Result {
        task_id: String,
        task: String,
        results: Vec<HostResult>,
    },
    Recap(Vec<(String, Recap)>),
}

/// A field as shown: secrets hidden before anything is cut or escaped.
fn text(value: &Value, key: &str, hide: &Masker) -> String {
    match value.get(key) {
        Some(Value::String(s)) => hide.text(s),
        Some(Value::Null) | None => String::new(),
        Some(other) => match hide.value(other) {
            Value::String(s) => s,
            other => other.to_string(),
        },
    }
}

fn cut(mut text: String, max: usize) -> String {
    if let Some((index, _)) = text.char_indices().nth(max) {
        text.truncate(index);
        text.push('…');
    }
    text
}

fn status(event: &str, result: &Value) -> Option<Status> {
    let kind = event
        .strip_prefix("v2_runner_item_on_")
        .or_else(|| event.strip_prefix("v2_runner_on_"))?;
    Some(match kind {
        "ok" if result.get("changed") == Some(&Value::Bool(true)) => Status::Changed,
        "ok" => Status::Ok,
        "failed" => Status::Failed,
        "skipped" => Status::Skipped,
        "unreachable" => Status::Unreachable,
        _ => return None,
    })
}

fn diffs(result: &Value, hide: &Masker) -> Vec<Diff> {
    let list = match result.get("diff") {
        Some(Value::Array(list)) => list.clone(),
        Some(single @ Value::Object(_)) => vec![single.clone()],
        _ => Vec::new(),
    };
    list.iter()
        .map(|d| Diff {
            header: text(d, "after_header", hide),
            before: text(d, "before", hide),
            after: text(d, "after", hide),
            prepared: text(d, "prepared", hide),
        })
        .filter(|d| d != &Diff::default())
        .collect()
}

/// ssh's own goodbye after a command on a shared connection
/// (`Shared connection to … closed.`): not something the task printed.
fn without_ssh_noise(stderr: &str) -> String {
    stderr
        .lines()
        .filter(|line| {
            let line = line.trim();
            !(line.starts_with("Shared connection to ") && line.ends_with(" closed."))
        })
        .collect::<Vec<_>>()
        .join("\n")
}

fn host_result(event: &str, host: &str, result: &Value, hide: &Masker) -> Option<HostResult> {
    let status = status(event, result)?;
    let (msg, stdout) = (text(result, "msg", hide), text(result, "stdout", hide));
    let stderr = without_ssh_noise(&text(result, "stderr", hide));
    // What went wrong for a failure, what it printed otherwise.
    let order = match status {
        Status::Failed | Status::Unreachable => [msg, stderr, stdout],
        _ => [msg, stdout, stderr],
    };
    let message = order
        .into_iter()
        .find(|m| !m.trim().is_empty())
        .unwrap_or_default();
    let detail = serde_json::to_string_pretty(&hide.value(result)).unwrap_or_default();
    Some(HostResult {
        host: hide.text(host),
        status,
        message: cut(message, MAX_MESSAGE),
        diff: diffs(result, hide),
        detail: cut(detail, MAX_DETAIL),
    })
}

/// A task's id is Ansible's own, never a secret: it joins events together.
fn id(task: &Value) -> String {
    let id = task.get("id").and_then(Value::as_str);
    id.unwrap_or_default().to_owned()
}

fn count(stats: &Value, key: &str) -> u64 {
    stats.get(key).and_then(Value::as_u64).unwrap_or(0)
}

/// One line of output; `None` for lines that are not an event we show.
pub fn parse_line(line: &str) -> Option<Event> {
    event(&serde_json::from_str(line.trim()).ok()?, &Masker::new(&[]))
}

/// A line of output with every secret hidden.
pub(super) enum Line {
    Event(Event),
    /// Not an event we show: its text.
    Other(String),
}

pub(super) fn read_line(line: &str, hide: &Masker) -> Line {
    match serde_json::from_str::<Value>(line.trim()) {
        Ok(value) => match event(&value, hide) {
            Some(event) => Line::Event(event),
            None => Line::Other(hide.value(&value).to_string()),
        },
        Err(_) => Line::Other(hide.text(line)),
    }
}

/// `hide` runs over everything taken from `value`; its structure is read
/// as it came, so a secret like `ok` cannot change what an event means.
fn event(value: &Value, hide: &Masker) -> Option<Event> {
    let event = value.get("_event")?.as_str()?;
    let task = value.get("task");
    match event {
        "v2_playbook_on_play_start" => Some(Event::Play {
            name: text(value.get("play")?, "name", hide),
        }),
        "v2_playbook_on_task_start" | "v2_playbook_on_handler_task_start" => Some(Event::Task {
            id: id(task?),
            name: text(task?, "name", hide),
        }),
        "v2_playbook_on_stats" => {
            let stats = value.get("stats")?.as_object()?;
            Some(Event::Recap(
                stats
                    .iter()
                    .map(|(host, s)| {
                        let recap = Recap {
                            ok: count(s, "ok"),
                            changed: count(s, "changed"),
                            failed: count(s, "failures"),
                            skipped: count(s, "skipped"),
                            unreachable: count(s, "unreachable"),
                            rescued: count(s, "rescued"),
                            ignored: count(s, "ignored"),
                        };
                        (hide.text(host), recap)
                    })
                    .collect(),
            ))
        }
        _ => {
            let hosts = value.get("hosts")?.as_object()?;
            let results: Vec<HostResult> = hosts
                .iter()
                .filter_map(|(host, result)| host_result(event, host, result, hide))
                .collect();
            let task = task?;
            (!results.is_empty()).then(|| Event::Result {
                task_id: id(task),
                task: text(task, "name", hide),
                results,
            })
        }
    }
}
