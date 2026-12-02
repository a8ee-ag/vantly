use super::{HostRow, HostState, RunState, RunView, apply};
use std::{collections::HashMap, time::SystemTime};
use vantly_core::ansible::{Event, HostResult, Recap, RunEvent, Status};

fn view() -> RunView {
    RunView {
        id: 0,
        playbook: "deploy".into(),
        check: true,
        started: SystemTime::UNIX_EPOCH,
        hosts: vec![HostRow {
            server_id: "s1".into(),
            name: "web 1".into(),
            production: false,
            alias: None,
            state: HostState::Checking,
        }],
        tasks: Vec::new(),
        current_task: None,
        cells: HashMap::new(),
        recap: Vec::new(),
        log: Vec::new(),
        state: RunState::Checking,
    }
}

fn result(status: Status) -> HostResult {
    HostResult {
        host: "web_1".into(),
        status,
        message: "done\nmore".into(),
        diff: Vec::new(),
        detail: "{}".into(),
    }
}

#[test]
fn a_run_fills_its_table_and_log_in_order() {
    let mut view = view();
    apply(
        &mut view,
        RunEvent::HostChecked {
            server_id: "s1".into(),
            alias: "web_1".into(),
            problem: None,
        },
    );
    assert_eq!(view.hosts[0].alias.as_deref(), Some("web_1"));
    assert_eq!(view.hosts[0].state, HostState::Ready);
    apply(&mut view, RunEvent::Started);
    assert_eq!(view.state, RunState::Running);
    apply(
        &mut view,
        RunEvent::Ansible(Event::Play { name: "all".into() }),
    );
    apply(
        &mut view,
        RunEvent::Ansible(Event::Task {
            id: "t1".into(),
            name: "apt".into(),
        }),
    );
    assert_eq!(view.current_task.as_deref(), Some("t1"));
    apply(
        &mut view,
        RunEvent::Ansible(Event::Result {
            task_id: "t1".into(),
            task: "apt".into(),
            results: vec![result(Status::Changed)],
        }),
    );
    assert_eq!(
        view.cells[&("t1".into(), "web_1".into())].status,
        Status::Changed
    );
    apply(
        &mut view,
        RunEvent::Ansible(Event::Recap(vec![(
            "web_1".into(),
            Recap {
                ok: 1,
                changed: 1,
                ..Recap::default()
            },
        )])),
    );
    apply(&mut view, RunEvent::Finished(Ok(0)));
    assert_eq!(view.state, RunState::Finished(Ok(0)));
    assert_eq!(view.current_task, None);
    assert_eq!(
        view.log,
        [
            "PLAY [all]",
            "TASK [apt]",
            "web_1: changed done",
            "web_1: ok=1 changed=1 failed=0 skipped=0 unreachable=0",
        ]
    );
}

#[test]
fn a_failed_check_is_kept_per_server() {
    let mut view = view();
    let problem = vantly_i18n::Message::from(vantly_i18n::Text::HostKeyNotConfirmed);
    apply(
        &mut view,
        RunEvent::HostChecked {
            server_id: "s1".into(),
            alias: "web_1".into(),
            problem: Some(problem.clone()),
        },
    );
    assert_eq!(view.hosts[0].state, HostState::Failed(problem));
    // A result for a task never announced still gets its column.
    apply(
        &mut view,
        RunEvent::Ansible(Event::Result {
            task_id: "t9".into(),
            task: "late".into(),
            results: vec![result(Status::Ok)],
        }),
    );
    assert_eq!(view.tasks, [("t9".to_owned(), "late".to_owned())]);
}
