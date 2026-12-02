use crate::docker::{
    Action, ActionError, Confirmation, ListError, MAX_REPLICAS, Mode, Problem, Request, State,
    available, confirmation, copies, list_command, parse, parse_replicas, scale_from,
};
use vantly_i18n::{Language, Message, Plural};

const OUTPUT: &str = include_str!("ps_output.txt");

fn id(c: char) -> String {
    std::iter::repeat_n(c, 64).collect()
}

#[test]
fn containers_are_grouped_by_swarm_service() {
    let snapshot = parse(OUTPUT).unwrap();
    let names: Vec<&str> = snapshot.groups.iter().map(|g| g.name.as_str()).collect();
    // A service with no copies here still shows up, so it can be scaled back.
    assert_eq!(names, ["idle", "node-exporter", "webapp"]);

    let webapp = &snapshot.groups[2];
    let service = webapp.service.as_ref().unwrap();
    assert_eq!(
        (service.mode, service.running, service.desired),
        (Mode::Replicated, 2, 4)
    );
    // Running copies by slot, the task id is hidden; finished copies last.
    let current: Vec<&str> = webapp.current().iter().map(|c| c.display_name()).collect();
    assert_eq!(current, ["webapp.1", "webapp.2"]);
    let finished: Vec<&str> = webapp.finished().iter().map(|c| c.display_name()).collect();
    assert_eq!(finished, ["webapp.1"]);

    let global = &snapshot.groups[1];
    assert_eq!(global.service.as_ref().unwrap().mode, Mode::Global);
    assert_eq!(scale_from(global), None);
    assert_eq!(scale_from(webapp), Some(4));
    assert_eq!(snapshot.groups[0].service.as_ref().unwrap().desired, 0);
}

#[test]
fn single_containers_keep_compose_project() {
    let snapshot = parse(OUTPUT).unwrap();
    let single: Vec<(&str, State, Option<&str>)> = snapshot
        .single
        .iter()
        .map(|c| (c.name.as_str(), c.state, c.compose_project.as_deref()))
        .collect();
    assert_eq!(
        single,
        [
            ("adhoc", State::Exited, None),
            ("webapp-postgres", State::Running, Some("webapp")),
        ]
    );
    assert_eq!(snapshot.single[1].status, "Up 9 days");
    assert_eq!(snapshot.single[1].short_id(), "dddddddddddd");
}

#[test]
fn docker_failures_are_explained() {
    assert_eq!(
        parse("@@ps\nsh: 1: docker: not found\n@@status 127\n@@services\n"),
        Err(ListError::NotInstalled)
    );
    assert_eq!(
        parse(
            "@@ps\npermission denied while trying to connect to the Docker daemon socket at unix:///var/run/docker.sock\n@@status 1\n@@services\n"
        ),
        Err(ListError::Denied)
    );
    // Newer Docker words it differently; still the socket.
    assert_eq!(
        parse(
            "@@ps\npermission denied while trying to connect to the docker API at unix:///var/run/docker.sock\n@@status 1\n@@services\n"
        ),
        Err(ListError::Denied)
    );
    // Any other "permission denied" is not about the docker group: its text
    // is shown as it is.
    assert_eq!(
        parse("@@ps\nopen /srv/compose.yml: permission denied\n@@status 1\n@@services\n"),
        Err(ListError::Failed(
            "open /srv/compose.yml: permission denied".into()
        ))
    );
    assert_eq!(
        parse(
            "@@ps\nCannot connect to the Docker daemon. Is the docker daemon running?\n@@status 1\n@@services\n"
        ),
        Err(ListError::Failed(
            "Cannot connect to the Docker daemon. Is the docker daemon running?".into()
        ))
    );
    // `timeout` on the server stopped a hung docker CLI.
    assert_eq!(
        parse("@@ps\n@@status 124\n@@services\n"),
        Err(ListError::NoAnswer(6))
    );
    assert!(matches!(parse("garbage"), Err(ListError::Malformed(_))));
    assert!(matches!(
        parse("@@ps\n{\"id\": broken\n@@status 0\n@@services\n"),
        Err(ListError::Malformed(_))
    ));
    // No Swarm and no containers is a valid, empty server.
    assert!(parse("@@ps\n@@status 0\n@@services\n").unwrap().is_empty());
}

/// One container row as Docker's `json` template function writes it.
fn row(id: char, name: &str, service: &str, project: &str) -> String {
    serde_json::json!({
        "id": self::id(id), "name": name, "image": "img", "state": "running",
        "status": "Up 1 hour", "service": service, "project": project,
    })
    .to_string()
}

#[test]
fn a_label_cannot_forge_rows_sections_or_services() {
    // A compose label (set by whoever starts the container, or baked into
    // its image) that tries to end the list and invent a broken service.
    let forged = "x\n@@services\nweb\treplicated\t0/9\n@@status 0";
    let output = format!(
        "@@ps\n{}\n{}\n@@status 0\n@@services\n@@swarm\n\"inactive\"\n",
        row('a', "evil", "", forged),
        row('b', "after", "", ""),
    );
    let snapshot = parse(&output).unwrap();
    let names: Vec<&str> = snapshot.single.iter().map(|c| c.name.as_str()).collect();
    // Both containers are still there, the label is kept as plain text...
    assert_eq!(names, ["after", "evil"]);
    assert_eq!(snapshot.single[1].compose_project.as_deref(), Some(forged));
    // ...and no service appeared, so no false "0 of 9 copies".
    assert!(snapshot.groups.is_empty());
    assert!(snapshot.problems().is_empty());
}

#[test]
fn swarm_labels_count_only_on_swarm() {
    let fake = row('a', "web", "web", "");
    // Not a Swarm node: the label means nothing, the container is a single.
    let off = format!("@@ps\n{fake}\n@@status 0\n@@services\n@@swarm\n\"inactive\"\n");
    let snapshot = parse(&off).unwrap();
    assert!(snapshot.groups.is_empty());
    assert_eq!(snapshot.single.len(), 1);
    // A manager knows its services: a name it doesn't have is not a copy.
    let services = r#"{"name":"api","mode":"replicated","replicas":"1/1"}"#;
    let manager =
        format!("@@ps\n{fake}\n@@status 0\n@@services\n{services}\n@@swarm\n\"active\"\n");
    let snapshot = parse(&manager).unwrap();
    assert_eq!(snapshot.single.len(), 1);
    assert_eq!(snapshot.groups.len(), 1);
    assert!(snapshot.groups[0].containers.is_empty());
    // A worker can't list services: the label is all there is.
    let worker = format!("@@ps\n{fake}\n@@status 0\n@@services\n@@swarm\n\"active\"\n");
    let snapshot = parse(&worker).unwrap();
    assert_eq!(snapshot.groups.len(), 1);
    assert!(snapshot.single.is_empty());
}

/// The real `docker service ls` line of a finished migration job.
#[test]
fn a_finished_swarm_job_is_not_a_problem() {
    let services = [
        r#"{"name":"db_migrator","mode":"replicated job","replicas":"0/1 (1/1 completed)"}"#,
        r#"{"name":"backfill","mode":"replicated job","replicas":"1/1 (0/1 completed)"}"#,
        r#"{"name":"stuck","mode":"replicated job","replicas":"0/2 (1/2 completed)"}"#,
        r#"{"name":"agents","mode":"global job","replicas":"0/3 (3/3 completed)"}"#,
    ]
    .join("\n");
    let output = format!("@@ps\n@@status 0\n@@services\n{services}\n@@swarm\n\"active\"\n");
    let snapshot = parse(&output).unwrap();
    let migrator = snapshot
        .groups
        .iter()
        .find(|g| g.name == "db_migrator")
        .unwrap();
    let service = migrator.service.as_ref().unwrap();
    assert_eq!(
        (
            service.mode,
            service.running,
            service.desired,
            service.completed
        ),
        (Mode::Job, 0, 1, Some(1))
    );
    assert!(!service.scalable());
    // Finished or still running: fine. Nothing running and not all done: a problem.
    assert_eq!(
        snapshot.problems(),
        [Problem::Replicas {
            service: "stuck".into(),
            running: 0,
            desired: 2,
        }]
    );
}

#[test]
fn docker_warnings_next_to_rows_are_skipped() {
    let output = format!(
        "@@ps\nWARNING: Error loading config file: /root/.docker/config.json: permission denied\n{}\n@@status 0\n@@services\n@@swarm\n\"inactive\"\n",
        row('a', "app", "", ""),
    );
    let snapshot = parse(&output).unwrap();
    assert_eq!(snapshot.single.len(), 1);
}

#[test]
fn list_command_formats_every_field_as_json() {
    let command = list_command();
    assert!(command.contains("docker ps -a --no-trunc"));
    assert!(command.contains(r#"{{json (.Label "com.docker.compose.project")}}"#));
    assert!(command.contains(r#"{{json .Replicas}}"#));
    assert!(command.contains("docker info --format '{{json .Swarm.LocalNodeState}}'"));
    // The templates sit in single quotes: none inside, so the shell sees no escapes.
    assert_eq!(command.matches('\'').count(), 6);
}

#[test]
fn actions_depend_on_state_and_swarm() {
    let snapshot = parse(OUTPUT).unwrap();
    let webapp = &snapshot.groups[2];
    assert_eq!(
        available(webapp.current()[0]),
        [Action::Restart, Action::Stop, Action::Remove]
    );
    // An old Swarm copy can only be cleaned up.
    assert_eq!(available(webapp.finished()[0]), [Action::Remove]);
    assert_eq!(
        available(&snapshot.single[0]),
        [Action::Start, Action::Remove]
    );
}

#[test]
fn commands_use_full_ids_and_checked_names() {
    let snapshot = parse(OUTPUT).unwrap();
    let postgres = &snapshot.single[1];
    let command = |action| Request::container(action, postgres).command().unwrap();
    let d = id('d');
    assert_eq!(command(Action::Restart), format!("docker restart {d} 2>&1"));
    assert_eq!(command(Action::Start), format!("docker start {d} 2>&1"));
    assert_eq!(command(Action::Stop), format!("docker stop {d} 2>&1"));
    assert_eq!(command(Action::Remove), format!("docker rm -f {d} 2>&1"));

    let webapp = &snapshot.groups[2];
    assert_eq!(
        Request::scale(webapp, 4, 6).command().unwrap(),
        "docker service scale --detach webapp=6 2>&1"
    );
    assert_eq!(
        Request::scale(webapp, 4, MAX_REPLICAS + 1).command(),
        Err(ActionError::TooMany)
    );

    // Anything that could reach the shell is refused, never quoted.
    let mut evil = Request::scale(webapp, 4, 2);
    evil.target = "x; rm -rf /".into();
    assert_eq!(evil.command(), Err(ActionError::BadTarget));
    let mut evil = Request::container(Action::Stop, postgres);
    evil.target = format!("{}$(reboot)", &d[..50]);
    assert_eq!(evil.command(), Err(ActionError::BadTarget));
}

#[test]
fn confirmation_follows_risk_and_production() {
    let snapshot = parse(OUTPUT).unwrap();
    let postgres = &snapshot.single[1];
    let copy = snapshot.groups[2].current()[0];

    // Restart outside production: a plain window.
    let rules = confirmation(&Request::container(Action::Restart, postgres), false);
    assert_eq!(
        (
            rules.change.clone(),
            rules.type_name.clone(),
            rules.swarm_hint
        ),
        (None, None, false)
    );
    assert!(rules.accepts(""));

    // Stop: "was → will be".
    let rules = confirmation(&Request::container(Action::Stop, postgres), false);
    let change = |rules: &Confirmation| {
        rules
            .change
            .as_ref()
            .map(|(a, b)| (Language::Russian.render(a), Language::Russian.render(b)))
    };
    assert_eq!(
        change(&rules),
        Some(("работает".into(), "остановлен".into()))
    );
    assert_eq!(rules.type_name, None);

    // Remove: type the name.
    let rules = confirmation(&Request::container(Action::Remove, postgres), false);
    assert_eq!(rules.type_name.as_deref(), Some("webapp-postgres"));
    assert!(!rules.accepts("webapp"));
    assert!(rules.accepts(" webapp-postgres "));

    // Production: even a restart needs the name.
    let rules = confirmation(&Request::container(Action::Restart, postgres), true);
    assert_eq!(rules.type_name.as_deref(), Some("webapp-postgres"));

    // A Swarm copy warns that it comes back; restart does not need the hint.
    let stop = confirmation(&Request::container(Action::Stop, copy), false);
    assert!(stop.swarm_hint);
    assert_eq!(
        confirmation(&Request::container(Action::Remove, copy), false)
            .type_name
            .as_deref(),
        Some("webapp.1")
    );
    assert!(!confirmation(&Request::container(Action::Restart, copy), false).swarm_hint);

    // Scale shows the copy counts and is typed on production only.
    let scale = Request::scale(&snapshot.groups[2], 4, 6);
    let rules = confirmation(&scale, false);
    assert_eq!(change(&rules), Some(("4 копии".into(), "6 копий".into())));
    assert_eq!(rules.type_name, None);
    assert_eq!(
        confirmation(&scale, true).type_name.as_deref(),
        Some("webapp")
    );
}

#[test]
fn replica_input_and_wording() {
    assert_eq!(parse_replicas(" 6 "), Ok(6));
    assert_eq!(parse_replicas("0"), Ok(0));
    assert_eq!(parse_replicas("-1"), Err(ActionError::TooMany));
    assert_eq!(parse_replicas("51"), Err(ActionError::TooMany));
    assert_eq!(parse_replicas("abc"), Err(ActionError::TooMany));
    // The wording itself is tested in i18n.
    assert_eq!(copies(4), Message::Count(4, Plural::Copies));
}
