use super::{
    Event, MASK, SecretAsk, Status, Target, aliases, find_ansible, inventory, known_hosts, mask,
    parse_line, secret_asks, ssh_config, syntax_check, valid_var,
};
use crate::servers::Server;
use std::path::Path;

/// Real `ansible.posix.jsonl` output of ansible-core 2.21 (paths replaced
/// with `/work`): a debug, a changed command, a skip, a failure, the recap,
/// a `--check --diff` copy and an unreachable host.
const EVENTS: &str = include_str!("fixtures/events.jsonl");

fn server(id: &str, name: &str, groups: &[&str]) -> Server {
    Server {
        id: id.into(),
        name: name.into(),
        host: "10.0.0.5".into(),
        port: 2222,
        user: "deploy".into(),
        production: false,
        key_id: Some("k".into()),
        host_key: Some("pin".into()),
        groups: groups.iter().map(|g| g.to_string()).collect(),
    }
}

#[test]
fn secrets_are_declared_in_the_opening_comments() {
    let text = "---\n# vantly: secret root_password Root password on the new machine\n#vantly: secret socks_password\n# vantly: secret root_password again\n# vantly: secret Bad-Name x\n# vantly: other thing\n# a plain comment\n- hosts: all\n# vantly: secret late_password after the play starts\n";
    assert_eq!(
        secret_asks(text),
        [
            SecretAsk {
                name: "root_password".into(),
                label: "Root password on the new machine".into()
            },
            SecretAsk {
                name: "socks_password".into(),
                label: String::new()
            },
        ]
    );
    assert!(valid_var("_x1"));
    assert!(!valid_var("1x"));
    assert!(!valid_var("x-y"));
}

#[test]
fn secret_values_never_show() {
    let secrets = ["hunter2", "hunter2-and-more", ""];
    assert_eq!(
        mask("pw=hunter2-and-more, again hunter2", &secrets),
        format!("pw={MASK}, again {MASK}")
    );
    assert_eq!(mask("nothing here", &secrets), "nothing here");
}

#[test]
fn aliases_are_safe_and_unique() {
    let servers = [
        server("a", "web 1", &[]),
        server("b", "web 1", &[]),
        server("c", "Прод", &[]),
        server("d", "db.main", &[]),
    ];
    assert_eq!(aliases(&servers), ["web_1", "web_1_2", "host", "db.main"]);
}

fn targets() -> Vec<Target> {
    let mut v6 = server("b", "db", &["db"]);
    v6.host = "[2001:db8::7]".into();
    v6.port = 22;
    vec![
        Target {
            alias: "web".into(),
            server: server("a", "web", &["web", "prod"]),
            user_key: "ssh-ed25519 AAAAuser".into(),
            host_key: "ssh-ed25519 AAAAhost1".into(),
        },
        Target {
            alias: "db".into(),
            server: v6,
            user_key: "ssh-ed25519 AAAAuser".into(),
            host_key: "ecdsa-sha2-nistp256 AAAAhost2".into(),
        },
    ]
}

#[test]
fn the_inventory_lists_hosts_and_groups() {
    assert_eq!(
        inventory(&targets()),
        "[all]\nweb\ndb\n\n[db]\ndb\n\n[prod]\nweb\n\n[web]\nweb\n"
    );
    assert_eq!(
        known_hosts(&targets()),
        "web ssh-ed25519 AAAAhost1\ndb ecdsa-sha2-nistp256 AAAAhost2\n"
    );
}

#[test]
fn the_ssh_config_pins_keys_and_reads_nothing_else() {
    let config = ssh_config(&targets(), Path::new("/run/x"));
    assert!(config.contains(
        "Host web\n  HostName 10.0.0.5\n  Port 2222\n  User deploy\n  HostKeyAlias web\n  IdentityFile \"/run/x/keys/web.pub\"\n"
    ));
    // IPv6 without brackets for ssh.
    assert!(config.contains("Host db\n  HostName 2001:db8::7\n  Port 22\n"));
    for rule in [
        "IdentitiesOnly yes",
        "PasswordAuthentication no",
        "StrictHostKeyChecking yes",
        "UserKnownHostsFile \"/run/x/known_hosts\"",
        "GlobalKnownHostsFile /dev/null",
        "UpdateHostKeys no",
    ] {
        assert!(config.contains(rule), "{rule}");
    }
    // Specific hosts come before `Host *`: ssh keeps the first value.
    assert!(config.find("Host web").unwrap() < config.find("Host *").unwrap());
}

#[test]
fn real_ansible_events_are_read() {
    let events: Vec<Event> = EVENTS.lines().filter_map(parse_line).collect();
    let statuses: Vec<(String, Status)> = events
        .iter()
        .filter_map(|e| match e {
            Event::Result { task, results, .. } => Some((task.clone(), results[0].status)),
            _ => None,
        })
        .collect();
    assert_eq!(
        statuses,
        [
            ("say".into(), Status::Ok),
            ("change".into(), Status::Changed),
            ("skip me".into(), Status::Skipped),
            ("fail".into(), Status::Failed),
            ("write file".into(), Status::Changed),
            // `debug` needs no connection: the first task that does finds the host gone.
            ("change".into(), Status::Unreachable),
        ]
    );
    assert!(matches!(&events[0], Event::Play { name } if name == "probe"));
    assert!(matches!(&events[1], Event::Task { name, .. } if name == "say"));

    let result = |task: &str| {
        events
            .iter()
            .find_map(|e| match e {
                Event::Result {
                    task: t, results, ..
                } if t == task => Some(results[0].clone()),
                _ => None,
            })
            .unwrap()
    };
    assert_eq!(result("say").message, "hello");
    assert_eq!(result("say").host, "localhost");
    assert_eq!(
        result("fail").message,
        "The command exited with a non-zero return code."
    );
    assert!(result("fail").detail.contains("\"stderr\": \"oops\""));
    let diff = &result("write file").diff[0];
    assert_eq!(
        (diff.before.as_str(), diff.after.as_str()),
        ("old line\n", "new line\n")
    );
    assert_eq!(diff.header, "/work/target.txt");

    let recap = events
        .iter()
        .find_map(|e| match e {
            Event::Recap(hosts) => Some(hosts[0].clone()),
            _ => None,
        })
        .unwrap();
    assert_eq!(recap.0, "localhost");
    assert_eq!(
        (recap.1.ok, recap.1.changed, recap.1.failed, recap.1.skipped),
        (2, 1, 1, 1)
    );

    // A raw command over a shared connection: its output, not ssh's goodbye.
    let raw = r#"{"_event": "v2_runner_on_ok", "hosts": {"web": {"changed": true, "rc": 0, "stderr": "Shared connection to 10.0.0.5 closed.\r\n", "stdout": "up 3 days"}}, "task": {"id": "1", "name": "uptime"}}"#;
    let Some(Event::Result { results, .. }) = parse_line(raw) else {
        panic!("not read");
    };
    assert_eq!(results[0].message, "up 3 days");
    assert_eq!(parse_line("not json"), None);
    assert_eq!(parse_line("{\"_event\": \"v2_playbook_on_start\"}"), None);
}

/// Needs ansible installed (`brew install ansible`); says so and passes
/// without it.
#[test]
fn ansible_checks_syntax_with_line_numbers() {
    let Some(ansible) = find_ansible() else {
        eprintln!("ansible-playbook not installed: syntax check not tried");
        return;
    };
    assert!(syntax_check(&ansible, "- hosts: all\n  tasks:\n    - raw: uptime\n").is_ok());
    let broken = syntax_check(
        &ansible,
        "- hosts: all\n  tasks:\n    - raw: uptime\n   bad: [\n",
    )
    .unwrap_err();
    let text = match broken {
        vantly_i18n::Message::Raw(text) => text,
        other => panic!("expected Ansible's own words, got {other:?}"),
    };
    assert!(text.contains("playbook.yml"), "{text}");
    assert!(
        !text.contains("vantly-run-"),
        "the private folder leaked: {text}"
    );
}

/// Real `ansible-doc --list --json` (a few modules) and `ansible-doc -j
/// ansible.builtin.copy` (options only) from ansible-core 2.21.
const MODULES: &str = include_str!("fixtures/modules.json");
const COPY_DOC: &str = include_str!("fixtures/copy_doc.json");

#[test]
fn module_lists_and_parameters_are_read() {
    use super::{parse_modules, parse_parameters, plain, valid_module};
    let modules = parse_modules(MODULES);
    let names: Vec<&str> = modules.iter().map(|m| m.name.as_str()).collect();
    assert!(names.contains(&"ansible.builtin.copy"));
    assert!(names.windows(2).all(|w| w[0] <= w[1]), "sorted");
    let copy = modules
        .iter()
        .find(|m| m.name == "ansible.builtin.copy")
        .unwrap();
    assert_eq!(copy.description, "Copy files to remote locations");

    let parameters = parse_parameters(COPY_DOC, "ansible.builtin.copy");
    // Required first: `dest` is the one copy needs.
    assert_eq!(parameters[0].name, "dest");
    assert!(parameters[0].required);
    let backup = parameters.iter().find(|p| p.name == "backup").unwrap();
    assert_eq!(
        (backup.kind.as_str(), backup.default.as_deref()),
        ("bool", Some("false"))
    );
    let content = parameters.iter().find(|p| p.name == "content").unwrap();
    assert!(
        content
            .description
            .starts_with("When used instead of src, sets"),
        "{}",
        content.description
    );
    assert!(parse_parameters(COPY_DOC, "ansible.builtin.apt").is_empty());
    assert!(parse_parameters("not json", "x").is_empty());

    assert_eq!(
        plain(
            "Use C(chattr) or O(dest=/tmp), see L(docs,https://x) and M(ansible.builtin.template)."
        ),
        "Use chattr or dest=/tmp, see docs and ansible.builtin.template."
    );
    assert_eq!(plain("A (plain) note, ABC(x"), "A (plain) note, ABC(x");
    assert!(valid_module("community.docker.docker_container"));
    assert!(!valid_module("--help"));
    assert!(!valid_module("a b"));
}

#[test]
fn error_lines_are_found_in_both_forms() {
    use super::error_line;
    assert_eq!(
        error_line("[ERROR]: YAML parsing failed\nOrigin: playbook.yml:4:4\n\n4   bad: ["),
        Some(4)
    );
    assert_eq!(
        error_line("The error appears to be in 'x': line 12, column 3"),
        Some(12)
    );
    assert_eq!(error_line("no place given"), None);
}

#[test]
fn the_installed_ansible_describes_its_modules() {
    let Some(ansible) = find_ansible() else {
        eprintln!("ansible not installed: ansible-doc not tried");
        return;
    };
    let copy = super::parameters(&ansible, "ansible.builtin.copy").unwrap();
    assert!(copy.iter().any(|p| p.name == "dest" && p.required));
    assert!(super::parameters(&ansible, "--version").unwrap().is_empty());
}

#[test]
fn plays_name_their_servers() {
    use super::{host_patterns, preselect};
    let text = "- name: web\n  hosts: \"web, edge:!db\"  # the front\n  tasks: []\n- hosts: all\n  tasks:\n    - hosts: not a play\n";
    assert_eq!(host_patterns(text), ["web", "edge", "all"]);
    let servers = [
        server("a", "front", &["web"]),
        server("b", "db main", &["db"]),
        server("c", "edge", &[]),
    ];
    assert_eq!(preselect("- hosts: web\n", &servers), ["a"]);
    assert_eq!(preselect("- hosts: db_main\n", &servers), ["b"]);
    assert_eq!(preselect("- hosts: edge\n", &servers), ["c"]);
    assert_eq!(preselect(text, &servers), ["a", "b", "c"]);
    assert!(preselect("- hosts: nobody\n", &servers).is_empty());
}

#[test]
fn file_changes_read_as_a_line_diff() {
    use super::{Change, line_diff};
    let diff = line_diff("a\nb\nc\n", "a\nB\nc\nd\n");
    assert_eq!(
        diff,
        [
            (Change::Same, "a".into()),
            (Change::Removed, "b".into()),
            (Change::Added, "B".into()),
            (Change::Same, "c".into()),
            (Change::Added, "d".into()),
        ]
    );
    assert_eq!(line_diff("", "x"), [(Change::Added, "x".into())]);
    assert_eq!(line_diff("x", ""), [(Change::Removed, "x".into())]);
}

#[test]
fn the_callback_decides_whether_playbooks_can_run() {
    use super::ready::{Readiness, read_answer, readiness_of};
    assert_eq!(
        read_answer(r#"{"ansible.posix.jsonl": {"doc": {}}}"#),
        Readiness::Ready
    );
    // `ansible-core` alone: no such plugin.
    assert_eq!(read_answer("{}\n"), Readiness::Incomplete);
    assert!(matches!(read_answer(""), Readiness::Broken(_)));
    assert!(matches!(read_answer("[]"), Readiness::Broken(_)));
    // Found, but `ansible-doc` is not next to it.
    let dir = tempfile::tempdir().unwrap();
    assert!(matches!(
        readiness_of(&super::Ansible::System(dir.path().join("ansible-playbook"))),
        Readiness::Broken(_)
    ));
}

#[test]
fn the_installed_ansible_answers() {
    if find_ansible().is_none() {
        eprintln!("ansible-playbook not installed: readiness not tried");
        return;
    }
    let state = super::readiness();
    assert!(
        !matches!(
            state,
            super::Readiness::Broken(_) | super::Readiness::Missing
        ),
        "{state:?}"
    );
}

#[cfg(unix)]
#[test]
fn the_own_copy_is_started_isolated_and_without_library_warnings() {
    use super::{
        Ansible,
        own::OwnAnsible,
        process::{Tool, command},
    };
    let dir = Path::new("/work");
    let own = Ansible::Own(OwnAnsible::at("/data/ansible".into()));
    let playbook = command(&own, Tool::Playbook, dir, dir);
    assert_eq!(
        playbook.get_program(),
        "/data/ansible/python/bin/python3.14"
    );
    let args: Vec<_> = playbook.get_args().collect();
    assert_eq!(args, ["-I", "-W", "ignore", "-m", "ansible", "playbook"]);
    let collections = playbook
        .get_envs()
        .find(|(key, _)| *key == "ANSIBLE_COLLECTIONS_PATH")
        .and_then(|(_, value)| value);
    assert_eq!(collections.unwrap(), "/data/ansible/collections");

    let system = Ansible::System("/opt/homebrew/bin/ansible-playbook".into());
    let doc = command(&system, Tool::Doc, dir, dir);
    assert_eq!(doc.get_program(), "/opt/homebrew/bin/ansible-doc");
    assert_eq!(doc.get_args().count(), 0);
}
