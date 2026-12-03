use super::{MASK, Masker, mask};
use crate::ansible::events::{Event, Line, read_line};
use serde_json::json;

/// Quotes, a backslash, an apostrophe and Cyrillic: every kind of escaping.
const SECRET: &str = r#"Pa"ss\1'ы"#;

/// Cyrillic the way Ansible prints JSON: a backslash, `u` and the code.
fn ascii(json: &str) -> String {
    json.replace('ы', &format!("\\{}", "u044b"))
}

fn read(value: serde_json::Value, secret: &str) -> Line {
    read_line(&value.to_string(), &Masker::new(&[secret]))
}

fn shown(line: Line) -> String {
    match line {
        Line::Event(event) => format!("{event:?}"),
        Line::Other(text) => text,
    }
}

fn result(result: serde_json::Value) -> serde_json::Value {
    json!({"_event": "v2_runner_on_ok", "task": {"id": "t1", "name": "n"}, "hosts": {"web": result}})
}

#[test]
fn a_secret_is_hidden_in_every_way_it_may_be_written() {
    for text in [
        SECRET.to_owned(),
        serde_json::to_string(SECRET).unwrap(),
        // Python's json.dumps, and its repr.
        ascii(r#""Pa\"ss\\1'ы""#),
        r#"'Pa"ss\\1\'ы'"#.to_owned(),
        // `| quote`.
        r#"'Pa"ss\1'"'"'ы'"#.to_owned(),
    ] {
        let hidden = mask(&text, &[SECRET]);
        assert!(hidden.contains(MASK), "{text} -> {hidden}");
        assert!(!hidden.contains("Pa"), "{text} -> {hidden}");
    }
}

#[test]
fn a_python_string_doubles_backslashes_only() {
    assert_eq!(mask(r#"'a"b\\c'"#, &[r#"a"b\c"#]), format!("'{MASK}'"));
}

#[test]
fn results_hide_secrets_before_they_are_escaped() {
    let line = read(
        result(json!({
            "msg": {"list": [SECRET, {SECRET: 1}]},
            "stdout": format!("echo {SECRET}"),
            "diff": {"after_header": SECRET, "before": SECRET, "after": SECRET, "prepared": SECRET},
        })),
        SECRET,
    );
    let Line::Event(Event::Result { results, .. }) = &line else {
        panic!("not read");
    };
    for text in [
        &results[0].detail,
        &results[0].message,
        &results[0].diff[0].header,
    ] {
        assert!(text.contains(MASK), "{text}");
        assert!(!text.contains("ss"), "{text}");
    }
    assert!(!shown(line).contains("Pa"));
}

#[test]
fn a_secret_at_the_cut_is_not_half_shown() {
    let secret = "hunter2-and-more";
    let long = format!("{}{secret} tail", "x".repeat(1995));
    let Line::Event(Event::Result { results, .. }) = read(result(json!({"msg": long})), secret)
    else {
        panic!("not read");
    };
    assert!(
        !results[0].message.contains("hun"),
        "{}",
        results[0].message
    );
    assert!(results[0].message.ends_with('…'));
}

#[test]
fn names_hosts_and_numbers_are_hidden_too() {
    for value in [
        json!({"_event": "v2_playbook_on_play_start", "play": {"name": "deploy 48151623"}}),
        json!({"_event": "v2_playbook_on_task_start", "task": {"id": "t1", "name": "set 48151623"}}),
        json!({"_event": "v2_playbook_on_stats", "stats": {"h48151623": {"ok": 1}}}),
        result(json!({"msg": 48151623, "pin": 48151623})),
        json!({"_event": "something_else", "48151623": ["48151623", 48151623]}),
    ] {
        let text = shown(read(value.clone(), "48151623"));
        assert!(!text.contains("48151623"), "{value} -> {text}");
        assert!(text.contains(MASK), "{value} -> {text}");
    }
}

#[test]
fn a_secret_that_looks_like_the_protocol_does_not_change_an_event() {
    for secret in ["_event", "hosts", "task", "name", "ok", "t1", "changed"] {
        let line = read(result(json!({"changed": true, "msg": "fine"})), secret);
        let Line::Event(Event::Result {
            task_id, results, ..
        }) = line
        else {
            panic!("{secret}: not read");
        };
        assert_eq!(task_id, "t1");
        assert_eq!(results[0].status, crate::ansible::Status::Changed);
    }
}

#[test]
fn lines_that_are_not_events_are_hidden() {
    let hide = Masker::new(&[SECRET]);
    for line in [
        format!("warning: {SECRET}"),
        serde_json::to_string(&json!({"a": SECRET})).unwrap(),
        ascii(r#"{"a": "Pa\"ss\\1'ы"}"#),
        // Cut short, so not JSON any more.
        ascii(r#"{"a": "Pa\"ss\\1'ы", "#),
    ] {
        let text = shown(read_line(&line, &hide));
        assert!(
            text.contains(MASK) && !text.contains("Pa"),
            "{line} -> {text}"
        );
    }
}
