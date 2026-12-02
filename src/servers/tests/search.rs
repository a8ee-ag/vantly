use crate::servers::{Server, views::matches_search};

#[test]
fn search_matches_the_name_only() {
    let server = Server {
        id: "a".into(),
        name: "srv-a".into(),
        host: "10.0.0.1".into(),
        port: 22,
        user: "root".into(),
        production: false,
        key_id: None,
        host_key: None,
        groups: Vec::new(),
    };
    assert!(matches_search(&server, ""));
    assert!(matches_search(&server, "  SRV "));
    assert!(!matches_search(&server, "10.0.0.1"));
}
