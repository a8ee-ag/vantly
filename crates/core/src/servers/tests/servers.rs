use crate::{
    servers::{EntryProblem, ServerDraft, ServerError, ServerStore, check_list, valid_id},
    storage::StoreError,
};
use vantly_secrets::{SessionKey, seal_file};

/// Writes `json` the way the app does: sealed under the file's name.
fn write_sealed(store: &ServerStore, session: &SessionKey, json: &[u8]) {
    std::fs::write(store.path(), seal_file(session, "servers.json", json)).unwrap();
}

fn draft() -> ServerDraft {
    ServerDraft {
        name: " my-server ".into(),
        host: "Example.COM.".into(),
        port: String::new(),
        user: "system_user1".into(),
        production: true,
        key_id: None,
        host_key: None,
        groups: String::new(),
    }
}

#[test]
fn draft_is_normalised_and_defaults_to_port_22() {
    let server = draft().validate("id".into()).unwrap();
    assert_eq!(
        (
            server.name.as_str(),
            server.host.as_str(),
            server.port,
            server.production
        ),
        ("my-server", "example.com", 22, true)
    );
}

#[test]
fn bad_fields_are_rejected() {
    let cases = [
        (
            ServerDraft {
                name: "  ".into(),
                ..draft()
            },
            ServerError::EmptyName,
        ),
        (
            ServerDraft {
                host: "ssh://example.com".into(),
                ..draft()
            },
            ServerError::InvalidHost,
        ),
        (
            ServerDraft {
                host: "exa mple.com".into(),
                ..draft()
            },
            ServerError::InvalidHost,
        ),
        (
            ServerDraft {
                port: "0".into(),
                ..draft()
            },
            ServerError::InvalidPort,
        ),
        (
            ServerDraft {
                port: "70000".into(),
                ..draft()
            },
            ServerError::InvalidPort,
        ),
        (
            ServerDraft {
                user: "root@host".into(),
                ..draft()
            },
            ServerError::InvalidUser,
        ),
    ];
    for (input, expected) in cases {
        assert_eq!(input.validate("id".into()), Err(expected));
    }
}

#[test]
fn ip_literals_are_hosts() {
    for host in ["203.0.113.7", "::1", "[2001:db8::1]"] {
        assert!(
            ServerDraft {
                host: host.into(),
                ..draft()
            }
            .validate("id".into())
            .is_ok(),
            "{host}"
        );
    }
}

#[test]
fn store_round_trips_and_treats_missing_file_as_empty() {
    let dir = tempfile::tempdir().unwrap();
    let session = SessionKey::generate();
    let store = ServerStore::at(dir.path().join("nested").join("servers.json"), &session);
    assert!(store.load().unwrap().is_empty());

    let servers = vec![draft().validate("a".into()).unwrap()];
    store.save(&servers).unwrap();

    assert_eq!(store.load().unwrap(), servers);
    assert!(!store.path().with_extension("json.tmp").exists());
}

#[test]
fn damaged_or_newer_files_are_errors_not_empty_lists() {
    let dir = tempfile::tempdir().unwrap();
    let session = SessionKey::generate();
    let store = ServerStore::at(dir.path().join("servers.json"), &session);

    write_sealed(&store, &session, b"{not json");
    assert!(matches!(store.load(), Err(StoreError::Corrupt(_))));

    write_sealed(&store, &session, br#"{"version": 99, "servers": []}"#);
    assert!(matches!(store.load(), Err(StoreError::NewerFormat)));

    // Plain JSON in place of the sealed file: refused, not trusted.
    std::fs::write(store.path(), br#"{"version": 1, "items": []}"#).unwrap();
    assert!(matches!(store.load(), Err(StoreError::NotSealed)));
}

#[test]
fn first_format_with_servers_field_still_loads() {
    let dir = tempfile::tempdir().unwrap();
    let session = SessionKey::generate();
    let store = ServerStore::at(dir.path().join("servers.json"), &session);
    write_sealed(
        &store,
        &session,
        br#"{"version":1,"servers":[{"id":"a","name":"n","host":"h","port":22,"user":"u","production":false}]}"#,
    );
    let servers = store.load().unwrap();
    assert_eq!((servers.len(), servers[0].key_id.clone()), (1, None));
}

#[test]
fn apply_order_follows_ids_and_keeps_unnamed_at_the_end() {
    use crate::servers::apply_order;
    let named = |id: &str| crate::servers::Server {
        id: id.into(),
        name: id.into(),
        host: "h".into(),
        port: 22,
        user: "u".into(),
        production: false,
        key_id: None,
        host_key: None,
        groups: Vec::new(),
    };
    let ids = |list: &[crate::servers::Server]| {
        list.iter()
            .map(|s| s.id.clone())
            .collect::<Vec<_>>()
            .join("")
    };
    let order = |text: &str| text.chars().map(String::from).collect::<Vec<_>>();
    let mut list: Vec<_> = ["a", "b", "c", "d"].into_iter().map(named).collect();
    assert!(apply_order(&mut list, &order("cabd")));
    assert_eq!(ids(&list), "cabd");
    assert!(!apply_order(&mut list, &order("cabd")));
    // A server added meanwhile is not in the dragged order: it stays last.
    list.push(named("e"));
    assert!(apply_order(&mut list, &order("dcab")));
    assert_eq!(ids(&list), "dcabe");
}

fn entry(id: &str) -> crate::servers::Server {
    crate::servers::Server {
        id: id.into(),
        name: "n".into(),
        host: "h".into(),
        port: 22,
        user: "u".into(),
        production: false,
        key_id: None,
        host_key: None,
        groups: Vec::new(),
    }
}

#[test]
fn ids_are_safe_for_thread_names() {
    assert!(valid_id(&crate::servers::new_id()));
    for bad in ["", "a\0b", "a b", "../x", "й", &"a".repeat(65)] {
        assert!(!valid_id(bad), "{bad:?}");
    }
}

#[test]
fn broken_entries_on_disk_are_reported_not_loaded() {
    let fine = vec![entry("a"), entry("b")];
    assert_eq!(check_list(&fine), Ok(()));
    let cases = [
        (vec![entry("a"), entry("a")], (1, EntryProblem::DuplicateId)),
        (vec![entry("a\0")], (0, EntryProblem::Id)),
        (
            vec![crate::servers::Server {
                host: String::new(),
                ..entry("a")
            }],
            (0, EntryProblem::Host),
        ),
        (
            vec![
                entry("a"),
                crate::servers::Server {
                    port: 0,
                    ..entry("b")
                },
            ],
            (1, EntryProblem::Port),
        ),
        (
            vec![crate::servers::Server {
                user: "u\n".into(),
                ..entry("a")
            }],
            (0, EntryProblem::User),
        ),
    ];
    for (list, expected) in cases {
        assert_eq!(check_list(&list), Err(expected));
    }

    // Through the store: the whole list is refused, nothing panics.
    let dir = tempfile::tempdir().unwrap();
    let session = SessionKey::generate();
    let store = ServerStore::at(dir.path().join("servers.json"), &session);
    write_sealed(
        &store,
        &session,
        br#"{"version":1,"items":[{"id":"a\u0000","name":"n","host":"h","port":22,"user":"u","production":false}]}"#,
    );
    assert!(matches!(store.load(), Err(StoreError::Invalid(_))));
}

#[test]
fn groups_are_typed_freely_and_kept_clean() {
    use crate::servers::{ServerError, parse_groups, valid_group};
    assert_eq!(
        parse_groups("web, DB;  web  edge_1"),
        Ok(vec!["web".into(), "db".into(), "edge_1".into()])
    );
    assert_eq!(parse_groups(""), Ok(Vec::new()));
    for bad in ["web-1", "all", "ungrouped", "1web", "веб", &"a".repeat(33)] {
        assert_eq!(parse_groups(bad), Err(ServerError::InvalidGroup), "{bad}");
    }
    let many: Vec<String> = (0..17).map(|n| format!("g{n}")).collect();
    assert_eq!(
        parse_groups(&many.join(",")),
        Err(ServerError::InvalidGroup)
    );
    assert!(valid_group("prod_web"));

    // Old files without groups still load; a hand-edited bad group does not.
    let old: crate::servers::Server = serde_json::from_str(
        r#"{"id":"a","name":"n","host":"h.example","port":22,"user":"u","production":false}"#,
    )
    .unwrap();
    assert!(old.groups.is_empty());
    let mut bad = old.clone();
    bad.groups = vec!["Web".into()];
    assert_eq!(
        crate::servers::check_list(&[bad]),
        Err((0, crate::servers::EntryProblem::Group))
    );
}
