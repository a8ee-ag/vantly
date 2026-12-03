//! Playbook runs for the whole app, like listener tabs: a run goes on while
//! the user looks at another section, and locking stops every run. What a
//! run shows lives here, in memory only.

use crate::{desktop::Session, i18n::Message, servers::Server};
use dioxus::{
    core::{Task, spawn_forever},
    prelude::*,
};
use std::{collections::HashMap, time::SystemTime};
use vantly_core::ansible::{Event, HostResult, Job, Recap, Run, RunEvent, RunEvents, Status};

/// Log lines kept per run.
const MAX_LOG: usize = 5000;
const BATCH: usize = 64;

#[derive(Clone, Debug, PartialEq)]
pub enum HostState {
    Checking,
    Ready,
    Failed(Message),
}

#[derive(Clone, Debug, PartialEq)]
pub struct HostRow {
    pub server_id: String,
    pub name: String,
    pub production: bool,
    /// The name Ansible uses, known once the server was checked.
    pub alias: Option<String>,
    pub state: HostState,
}

#[derive(Clone, Debug, PartialEq)]
pub enum RunState {
    Checking,
    Running,
    /// Exit code of `ansible-playbook`, or why the run did not happen.
    Finished(Result<i32, Message>),
}

#[derive(Clone, Debug)]
pub struct RunView {
    pub id: u64,
    pub playbook: String,
    pub check: bool,
    pub started: SystemTime,
    pub hosts: Vec<HostRow>,
    /// `(task id, task name)` in the order they started.
    pub tasks: Vec<(String, String)>,
    pub current_task: Option<String>,
    /// By `(task id, alias)`.
    pub cells: HashMap<(String, String), HostResult>,
    pub recap: Vec<(String, Recap)>,
    pub log: Vec<String>,
    pub state: RunState,
}

struct Running {
    run: Run,
    task: Task,
}

/// Shared through context; the signals belong to the root scope.
#[derive(Clone, Copy)]
pub struct Runs {
    pub list: Signal<Vec<RunView>>,
    running: Signal<HashMap<u64, Running>>,
    next_id: Signal<u64>,
}

pub fn use_runs(session: Session) -> Runs {
    let runs = use_context_provider(|| Runs {
        list: Signal::new_in_scope(Vec::new(), ScopeId::ROOT),
        running: Signal::new_in_scope(HashMap::new(), ScopeId::ROOT),
        next_id: Signal::new_in_scope(0, ScopeId::ROOT),
    });
    // Locking stops every run and forgets what they showed.
    use_effect(move || {
        if session.read().is_none() {
            runs.close_all();
        }
    });
    runs
}

impl Runs {
    pub fn start(mut self, playbook: String, servers: &[Server], job: Job) -> u64 {
        let id = *self.next_id.peek();
        self.next_id.set(id + 1);
        self.list.write().push(RunView {
            id,
            playbook,
            check: job.check,
            started: SystemTime::now(),
            hosts: servers
                .iter()
                .map(|s| HostRow {
                    server_id: s.id.clone(),
                    name: s.name.clone(),
                    production: s.production,
                    alias: None,
                    state: HostState::Checking,
                })
                .collect(),
            tasks: Vec::new(),
            current_task: None,
            cells: HashMap::new(),
            recap: Vec::new(),
            log: Vec::new(),
            state: RunState::Checking,
        });
        let (run, events) = Run::start(job);
        let task = spawn_forever(pump(self, id, events));
        self.running.write().insert(id, Running { run, task });
        id
    }

    /// A run is going on.
    pub fn live(self) -> bool {
        let list = self.list.read();
        list.iter()
            .any(|run| !matches!(run.state, RunState::Finished(_)))
    }

    /// Ends `ansible-playbook`; the run reports that it stopped.
    pub fn stop(self, id: u64) {
        if let Some(running) = self.running.peek().get(&id) {
            running.run.stop();
        }
    }

    /// Stops it if it still runs and forgets it.
    pub fn close(mut self, id: u64) {
        if self.running.peek().contains_key(&id)
            && let Some(running) = self.running.write().remove(&id)
        {
            running.task.cancel();
        }
        self.list.write().retain(|run| run.id != id);
    }

    fn close_all(mut self) {
        for (_, running) in self.running.write().drain() {
            running.task.cancel();
        }
        if !self.list.peek().is_empty() {
            self.list.write().clear();
        }
    }
}

async fn pump(runs: Runs, id: u64, mut events: RunEvents) {
    while let Some(first) = events.recv().await {
        let mut batch = vec![first];
        while batch.len() < BATCH {
            match events.try_recv() {
                Ok(event) => batch.push(event),
                Err(_) => break,
            }
        }
        let mut list = runs.list;
        let mut all = list.write();
        let Some(view) = all.iter_mut().find(|run| run.id == id) else {
            return;
        };
        for event in batch {
            apply(view, event);
        }
    }
}

fn log(view: &mut RunView, line: String) {
    if view.log.len() < MAX_LOG {
        view.log.push(line);
    }
}

fn mark(status: Status) -> &'static str {
    match status {
        Status::Ok => "ok",
        Status::Changed => "changed",
        Status::Failed => "FAILED",
        Status::Skipped => "skipped",
        Status::Unreachable => "UNREACHABLE",
    }
}

pub(crate) fn apply(view: &mut RunView, event: RunEvent) {
    match event {
        RunEvent::HostChecked {
            server_id,
            alias,
            problem,
        } => {
            if let Some(row) = view.hosts.iter_mut().find(|h| h.server_id == server_id) {
                row.alias = Some(alias);
                row.state = match problem {
                    Some(message) => HostState::Failed(message),
                    None => HostState::Ready,
                };
            }
        }
        RunEvent::Started => view.state = RunState::Running,
        RunEvent::Ansible(Event::Play { name }) => log(view, format!("PLAY [{name}]")),
        RunEvent::Ansible(Event::Task { id, name }) => {
            log(view, format!("TASK [{name}]"));
            if !view.tasks.iter().any(|(known, _)| *known == id) {
                view.tasks.push((id.clone(), name));
            }
            view.current_task = Some(id);
        }
        RunEvent::Ansible(Event::Result {
            task_id,
            task,
            results,
        }) => {
            if !view.tasks.iter().any(|(known, _)| *known == task_id) {
                view.tasks.push((task_id.clone(), task));
            }
            for result in results {
                let line = format!(
                    "{}: {} {}",
                    result.host,
                    mark(result.status),
                    result.message.lines().next().unwrap_or_default()
                );
                log(view, line.trim_end().to_owned());
                view.cells
                    .insert((task_id.clone(), result.host.clone()), result);
            }
        }
        RunEvent::Ansible(Event::Recap(recap)) => {
            for (host, r) in &recap {
                log(
                    view,
                    format!(
                        "{host}: ok={} changed={} failed={} skipped={} unreachable={}",
                        r.ok, r.changed, r.failed, r.skipped, r.unreachable
                    ),
                );
            }
            view.recap = recap;
        }
        RunEvent::Log(line) => log(view, line),
        RunEvent::Finished(result) => {
            view.state = RunState::Finished(result);
            view.current_task = None;
        }
    }
}

#[cfg(test)]
#[path = "tests/runs.rs"]
mod tests;
