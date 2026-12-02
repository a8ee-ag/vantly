use super::connection_fields;
use crate::servers::Server;

fn server() -> Server {
    Server {
        id: "s".into(),
        name: "my-server".into(),
        host: "example.com".into(),
        port: 22,
        user: "root".into(),
        key_id: Some("k".into()),
        host_key: None,
        production: false,
        groups: Vec::new(),
    }
}

#[test]
fn renaming_or_marking_prod_keeps_the_tunnel() {
    let before = server();
    let after = Server {
        name: "my-server prod".into(),
        production: true,
        ..server()
    };
    assert!(connection_fields(&before) == connection_fields(&after));
}

#[test]
fn connection_changes_restart_the_tunnel() {
    let before = server();
    for after in [
        Server {
            host: "other.example.com".into(),
            ..server()
        },
        Server {
            port: 2222,
            ..server()
        },
        Server {
            user: "deploy".into(),
            ..server()
        },
        Server {
            key_id: Some("k2".into()),
            ..server()
        },
        Server {
            host_key: Some("SHA256:x".into()),
            ..server()
        },
    ] {
        assert!(connection_fields(&before) != connection_fields(&after));
    }
}
