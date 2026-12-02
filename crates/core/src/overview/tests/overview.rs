use crate::{
    docker::{Health, Problem, State, parse, problems_from},
    metrics::{Disk, Memory, Sample, ServerMetrics, Update},
    overview::{Counts, Severity, counts, issues},
    servers::Server,
};
use std::collections::HashMap;
use vantly_i18n::{Language, Message};

fn server(id: &str, key: Option<&str>) -> Server {
    Server {
        id: id.into(),
        name: format!("srv-{id}"),
        host: "10.0.0.1".into(),
        port: 22,
        user: "root".into(),
        production: false,
        key_id: key.map(Into::into),
        host_key: None,
        groups: Vec::new(),
    }
}

fn sample(cpu: f32, memory_used: u64, disks: &[(&str, u64)]) -> Sample {
    Sample {
        cpu_percent: Some(cpu),
        cpus: 2,
        memory: Memory {
            total_kb: 100,
            available_kb: 100 - memory_used,
            swap_total_kb: 0,
            swap_free_kb: 0,
        },
        load: [0.0; 3],
        uptime_secs: 60,
        rx_per_sec: None,
        tx_per_sec: None,
        disks: disks
            .iter()
            .map(|(mount, used)| Disk {
                device: "/dev/sda1".into(),
                mount: (*mount).into(),
                used_kb: *used,
                available_kb: 100 - used,
            })
            .collect(),
    }
}

fn live(sample: Sample, docker: Vec<Problem>) -> ServerMetrics {
    let mut metrics = ServerMetrics::default();
    metrics.apply(Update::Online {
        system: String::new(),
    });
    metrics.apply(Update::Sample(sample));
    metrics.apply(Update::Docker(docker));
    metrics
}

fn texts(found: &[crate::overview::Issue]) -> Vec<(Severity, &str, String)> {
    found
        .iter()
        .map(|i| {
            (
                i.severity,
                i.server.as_str(),
                Language::Russian.render(&i.text),
            )
        })
        .collect()
}

#[test]
fn issues_cover_keys_connection_usage_and_docker() {
    let servers = vec![
        server("a", None),
        server("b", Some("gone")),
        server("c", Some("k")),
        server("d", Some("k")),
        server("e", Some("k")),
        server("f", Some("k")),
    ];
    let mut board = HashMap::new();
    let mut failed = ServerMetrics::default();
    failed.apply(Update::Failed("нет связи".into()));
    board.insert("c".to_owned(), failed);
    board.insert(
        "d".to_owned(),
        live(
            sample(85.0, 95, &[("/", 50), ("/data", 91)]),
            vec![Problem::Replicas {
                service: "web".into(),
                running: 3,
                desired: 4,
            }],
        ),
    );
    // Connecting: nothing to say yet.
    board.insert("e".to_owned(), ServerMetrics::default());
    // All fine.
    board.insert("f".to_owned(), live(sample(10.0, 20, &[("/", 30)]), vec![]));

    let found = issues(&servers, &board, |id| id == "k");
    assert_eq!(
        texts(&found),
        [
            (
                Severity::Critical,
                "srv-c",
                "не в сети: нет связи".to_owned()
            ),
            (Severity::Critical, "srv-d", "память 95%".to_owned()),
            (Severity::Critical, "srv-d", "диск /data 91%".to_owned()),
            (Severity::Warning, "srv-a", "ключ не выбран".to_owned()),
            (Severity::Warning, "srv-b", "ключ удалён".to_owned()),
            (Severity::Warning, "srv-d", "CPU 85%".to_owned()),
            (
                Severity::Warning,
                "srv-d",
                "Swarm web: копий 3 из 4".to_owned()
            ),
        ]
    );
    assert_eq!(
        counts(&servers, &board),
        Counts {
            total: 6,
            online: 2,
            offline: 1
        }
    );
}

#[test]
fn a_failed_server_shows_only_the_connection_problem() {
    // Old numbers stay in the history, but they are not current.
    let mut metrics = live(sample(99.0, 99, &[]), vec![Problem::Restarting("x".into())]);
    metrics.apply(Update::Failed("таймаут".into()));
    let board = HashMap::from([("a".to_owned(), metrics)]);
    let found = issues(&[server("a", Some("k"))], &board, |_| true);
    assert_eq!(
        texts(&found),
        [(Severity::Critical, "srv-a", "не в сети: таймаут".to_owned())]
    );
}

#[test]
fn a_halted_server_asks_for_a_retry() {
    let mut metrics = live(sample(10.0, 10, &[]), vec![]);
    metrics.apply(Update::Halted("ключ не принят".into()));
    assert!(matches!(metrics.status, crate::metrics::Status::Halted(_)));
    let board = HashMap::from([("a".to_owned(), metrics)]);
    let found = issues(&[server("a", Some("k"))], &board, |_| true);
    assert_eq!(
        texts(&found),
        [(
            Severity::Critical,
            "srv-a",
            "остановлено: ключ не принят".to_owned()
        )]
    );
    assert!(found[0].retry);
    // Ordinary problems are not "retry" ones.
    let mut failed = live(sample(10.0, 10, &[]), vec![]);
    failed.apply(Update::Failed("таймаут".into()));
    let board = HashMap::from([("a".to_owned(), failed)]);
    assert!(!issues(&[server("a", Some("k"))], &board, |_| true)[0].retry);
}

#[test]
fn docker_problems_ignore_stopped_containers() {
    // The fixture: webapp 2/4, an exited one-off container, healthy copies.
    let snapshot = parse(include_str!("../../docker/tests/ps_output.txt")).unwrap();
    assert_eq!(
        snapshot.problems(),
        [Problem::Replicas {
            service: "webapp".into(),
            running: 2,
            desired: 4,
        }]
    );
}

#[test]
fn unhealthy_and_restarting_containers_are_problems() {
    let id = |c: char| std::iter::repeat_n(c, 64).collect::<String>();
    let row = |c: char, name: &str, state: &str, status: &str| {
        let row = serde_json::json!({
            "id": id(c), "name": name, "image": "img", "state": state,
            "status": status, "service": "", "project": "",
        });
        format!("{row}\n")
    };
    let output = format!(
        "@@ps\n{}{}{}{}@@status 0\n@@services\n",
        row('a', "api", "running", "Up 2 minutes (unhealthy)"),
        row('b', "worker", "restarting", "Restarting (1) 5 seconds ago"),
        row('c', "web", "running", "Up 1 hour (health: starting)"),
        row('d', "old", "exited", "Exited (137) 1 hour ago"),
    );
    let snapshot = parse(&output).unwrap();
    // Sorted by name: api, old, web, worker.
    let health: Vec<Health> = snapshot.single.iter().map(|c| c.health()).collect();
    assert_eq!(
        health,
        [
            Health::Unhealthy,
            Health::None,
            Health::Starting,
            Health::None
        ]
    );
    assert_eq!(snapshot.single[3].state, State::Restarting);
    assert_eq!(
        snapshot.problems(),
        [
            Problem::Unhealthy("api".into()),
            Problem::Restarting("worker".into()),
        ]
    );
    assert!(Problem::Unhealthy("api".into()).is_critical());
    assert!(
        !Problem::Replicas {
            service: "s".into(),
            running: 1,
            desired: 2
        }
        .is_critical()
    );
}

#[test]
fn docker_errors_become_problems_only_when_docker_is_there() {
    use crate::docker::ListError;
    assert_eq!(problems_from(Err(ListError::NotInstalled)), []);
    assert_eq!(problems_from(Err(ListError::Denied)), []);
    assert_eq!(
        problems_from(Err(ListError::Failed("daemon".into()))),
        [Problem::Unavailable(Message::raw("daemon"))]
    );
}
