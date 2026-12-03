use super::syntax_check;
use crate::ansible::find_ansible;
use vantly_i18n::Message;

/// A playbook whose check tries `lookup` while Ansible reads it.
fn playbook(lookup: &str) -> String {
    format!("- import_playbook: \"{{{{ lookup({lookup}) }}}}.yml\"\n")
}

/// Needs ansible installed; says so and passes without it.
#[test]
fn checking_a_playbook_cannot_run_write_or_connect() {
    let Some(ansible) = find_ansible() else {
        eprintln!("ansible-playbook not installed: the sandbox was not tried");
        return;
    };
    let dir = tempfile::tempdir().unwrap();
    let (touched, written) = (dir.path().join("touched"), dir.path().join("written"));
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    listener.set_nonblocking(true).unwrap();
    let url = format!("http://{}/x", listener.local_addr().unwrap());

    for lookup in [
        format!("'pipe', 'touch {}'", touched.display()),
        format!("'password', '{} length=8'", written.display()),
        format!("'url', '{url}'"),
    ] {
        let problem = syntax_check(&ansible, &playbook(&lookup)).unwrap_err();
        let Message::Raw(text) = problem else {
            panic!("expected Ansible's own words, got {problem:?}");
        };
        // It got as far as the lookup, and the lookup was refused.
        assert!(text.contains("not permitted"), "{lookup}: {text}");
        assert!(text.contains("playbook.yml:1"), "{lookup}: {text}");
        assert!(!text.contains("vantly-run-"), "{lookup}: {text}");
    }
    assert!(!touched.exists());
    assert!(!written.exists());
    assert!(listener.accept().is_err(), "the check connected");
}
