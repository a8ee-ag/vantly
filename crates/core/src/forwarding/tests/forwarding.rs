use super::{Kind, KindChoice, Rule, RuleDraft, RuleError, check_rules, socks};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use vantly_i18n::{Message, Text};

fn local(name: &str, server: &str, mac: u16) -> Rule {
    Rule {
        id: name.into(),
        name: name.into(),
        server_id: server.into(),
        kind: Kind::Local {
            local_port: mac,
            remote_host: "localhost".into(),
            remote_port: 5432,
        },
        autostart: false,
    }
}

#[test]
fn local_rule_validates_and_summarises() {
    let draft = RuleDraft {
        name: " Postgres ".into(),
        server_id: Some("s".into()),
        local_port: "15432".into(),
        remote_port: "5432".into(),
        ..RuleDraft::default()
    };
    let rule = draft.validate("r".into(), &[]).unwrap();
    assert_eq!(rule.name, "Postgres");
    assert_eq!(rule.kind.summary(), Message::raw("15432 → localhost:5432"));
    assert_eq!(
        RuleDraft::from(&rule).validate("r".into(), &[]).unwrap(),
        rule
    );
}

#[test]
fn bad_input_is_rejected() {
    let base = RuleDraft {
        name: "x".into(),
        server_id: Some("s".into()),
        local_port: "1080".into(),
        remote_port: "22".into(),
        ..RuleDraft::default()
    };
    let check = |draft: RuleDraft| draft.validate("r".into(), &[]).unwrap_err();
    assert_eq!(
        check(RuleDraft {
            name: " ".into(),
            ..base.clone()
        }),
        RuleError::Name
    );
    assert_eq!(
        check(RuleDraft {
            server_id: None,
            ..base.clone()
        }),
        RuleError::Server
    );
    assert_eq!(
        check(RuleDraft {
            local_port: "0".into(),
            ..base.clone()
        }),
        RuleError::Port(Text::FieldMacPort)
    );
    assert_eq!(
        check(RuleDraft {
            remote_port: "70000".into(),
            ..base.clone()
        }),
        RuleError::Port(Text::FieldServerPort)
    );
    assert_eq!(
        check(RuleDraft {
            remote_host: "a b".into(),
            ..base.clone()
        }),
        RuleError::Host(Text::FieldServerHost)
    );
    let socks = RuleDraft {
        kind: KindChoice::Socks,
        remote_port: String::new(),
        ..base
    };
    assert!(matches!(
        socks.validate("r".into(), &[]).unwrap().kind,
        Kind::Socks { local_port: 1080 }
    ));
}

#[test]
fn ports_must_not_clash() {
    let taken = local("Postgres", "s", 15432);
    let mac = RuleDraft {
        name: "y".into(),
        server_id: Some("other".into()),
        kind: KindChoice::Socks,
        local_port: "15432".into(),
        ..RuleDraft::default()
    };
    assert_eq!(
        mac.validate("r".into(), std::slice::from_ref(&taken))
            .unwrap_err(),
        RuleError::MacPortTaken(15432, "Postgres".into())
    );
    let remote = |server: &str| RuleDraft {
        name: "z".into(),
        server_id: Some(server.into()),
        kind: KindChoice::Remote,
        remote_port: "8080".into(),
        local_port: "3000".into(),
        ..RuleDraft::default()
    };
    let first = remote("s").validate("a".into(), &[]).unwrap();
    assert!(matches!(
        remote("s").validate("b".into(), std::slice::from_ref(&first)),
        Err(RuleError::ServerPortTaken(8080, _))
    ));
    // The same port on another server is fine.
    assert!(remote("t").validate("b".into(), &[first]).is_ok());
}

#[test]
fn old_and_new_rule_files_parse() {
    let json = r#"{"id":"r","name":"n","server_id":"s","kind":{"type":"socks","local_port":1080}}"#;
    let rule: Rule = serde_json::from_str(json).unwrap();
    assert_eq!(rule.kind, Kind::Socks { local_port: 1080 });
    assert!(!rule.autostart);
}

async fn socks_target(request: Vec<u8>) -> (Result<(String, u16), String>, Vec<u8>) {
    let (mut client, mut server) = tokio::io::duplex(256);
    client.write_all(&request).await.unwrap();
    let result = socks::accept(&mut server).await;
    drop(server);
    let mut answer = Vec::new();
    client.read_to_end(&mut answer).await.unwrap();
    (result, answer)
}

#[test]
fn socks_handshake_reads_domain_ipv4_and_rejects_auth() {
    crate::ssh::block_on(async {
        let mut domain = vec![5, 1, 0, 5, 1, 0, 3, 7];
        domain.extend_from_slice(b"example");
        domain.extend_from_slice(&443u16.to_be_bytes());
        let (result, answer) = socks_target(domain).await;
        assert_eq!(result, Ok(("example".into(), 443)));
        assert_eq!(answer, [5, 0]);

        let ipv4 = vec![5, 1, 0, 5, 1, 0, 1, 10, 0, 0, 7, 0, 22];
        assert_eq!(socks_target(ipv4).await.0, Ok(("10.0.0.7".into(), 22)));

        // Only username/password offered: refused with 0xFF.
        let (result, answer) = socks_target(vec![5, 1, 2]).await;
        assert!(result.is_err());
        assert_eq!(answer, [5, 0xFF]);
    });
}

#[test]
fn socks_handshake_reads_ipv6() {
    crate::ssh::block_on(async {
        let mut ipv6 = vec![5, 1, 0, 5, 1, 0, 4];
        ipv6.extend_from_slice(&std::net::Ipv6Addr::LOCALHOST.octets());
        ipv6.extend_from_slice(&8080u16.to_be_bytes());
        assert_eq!(socks_target(ipv6).await.0, Ok(("::1".into(), 8080)));
    });
}

#[test]
fn socks_handshake_refuses_what_it_does_not_support() {
    crate::ssh::block_on(async {
        // Greeting answer, then the SOCKS reply with the given code.
        let refused = |code: u8| vec![5, 0, 5, code, 0, 1, 0, 0, 0, 0, 0, 0];

        // Unknown address type 9: "address type not supported".
        let (result, answer) = socks_target(vec![5, 1, 0, 5, 1, 0, 9]).await;
        assert!(result.is_err());
        assert_eq!(answer, refused(0x08));

        // BIND (2) instead of CONNECT: "command not supported".
        let (result, answer) = socks_target(vec![5, 1, 0, 5, 2, 0, 1, 1, 2, 3, 4, 0, 80]).await;
        assert!(result.is_err());
        assert_eq!(answer, refused(0x07));

        // A domain of zero length is not a target.
        let (result, answer) = socks_target(vec![5, 1, 0, 5, 1, 0, 3, 0, 0, 80]).await;
        assert!(result.is_err());
        assert_eq!(answer, refused(0x08));
    });
}

#[test]
fn socks_handshake_gives_up_on_a_silent_client() {
    crate::ssh::block_on(async {
        let (_client, mut server) = tokio::io::duplex(256);
        let started = std::time::Instant::now();
        // The client never writes: without the timeout this waits forever.
        assert!(socks::accept(&mut server).await.is_err());
        assert!(started.elapsed() >= socks::HANDSHAKE);
    });
}

fn draft_with_host(host: &str) -> RuleDraft {
    RuleDraft {
        name: "x".into(),
        server_id: Some("s".into()),
        local_port: "15432".into(),
        remote_host: host.into(),
        remote_port: "5432".into(),
        ..RuleDraft::default()
    }
}

#[test]
fn ipv6_host_loses_its_brackets() {
    let host_of = |text: &str| match draft_with_host(text).validate("r".into(), &[]) {
        Ok(Rule {
            kind: Kind::Local { remote_host, .. },
            ..
        }) => Ok(remote_host),
        Ok(_) => unreachable!(),
        Err(error) => Err(error),
    };
    // Stored bare: that is what the SSH server and `connect` understand.
    assert_eq!(host_of("[::1]"), Ok("::1".into()));
    assert_eq!(host_of("::1"), Ok("::1".into()));
    assert_eq!(host_of(" db.internal "), Ok("db.internal".into()));
    let bad = Err(RuleError::Host(Text::FieldServerHost));
    for text in [
        "[]",
        "[::1",
        "::1]",
        "a[b]",
        "[db]x",
        "host:5432",
        "[db.internal]",
    ] {
        assert_eq!(host_of(text), bad, "{text}");
    }
    // Shown with brackets next to the port.
    let rule = draft_with_host("[::1]").validate("r".into(), &[]).unwrap();
    assert_eq!(rule.kind.summary(), Message::raw("15432 → [::1]:5432"));
}

#[test]
fn loaded_rules_are_checked_like_the_form() {
    let mut zero = local("Zero", "s", 0);
    zero.id = "zero".into();
    let mut clash = local("Clash", "s", 15432);
    clash.id = "clash".into();
    let mut bracketed = local("V6", "s", 15433);
    bracketed.kind = Kind::Local {
        local_port: 15433,
        remote_host: "[::1]".into(),
        remote_port: 5432,
    };
    let mut twin = local("Twin", "s", 15434);
    twin.id = "Postgres".into();
    let rules = vec![local("Postgres", "s", 15432), zero, clash, bracketed, twin];
    let (good, bad) = check_rules(&rules);
    assert_eq!(
        good.iter().map(|r| r.id.as_str()).collect::<Vec<_>>(),
        ["Postgres", "V6"]
    );
    assert!(matches!(
        good[1].kind,
        Kind::Local { ref remote_host, .. } if remote_host == "::1"
    ));
    assert_eq!(
        bad,
        vec![
            ("zero".into(), RuleError::Port(Text::FieldMacPort)),
            (
                "clash".into(),
                RuleError::MacPortTaken(15432, "Postgres".into())
            ),
            ("Postgres".into(), RuleError::Duplicate),
        ]
    );
}
