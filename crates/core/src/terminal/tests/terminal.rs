use super::{
    Event, Shell, Tabs,
    shell::thread_name,
    stream::{GIVE_UP, QUIET, Settle, Utf8Stream},
};
use crate::servers::Server;
use std::time::{Duration, Instant};
use vantly_i18n::{Message, Text};

#[test]
fn utf8_split_across_packets_is_joined() {
    let mut stream = Utf8Stream::default();
    let bytes = "привет".as_bytes();
    assert_eq!(stream.push(&bytes[..3]), "п");
    assert_eq!(stream.push(&bytes[3..]), "ривет");
}

#[test]
fn utf8_invalid_bytes_become_replacement() {
    let mut stream = Utf8Stream::default();
    assert_eq!(stream.push(b"a\xffb"), "a\u{FFFD}b");
    assert_eq!(stream.push(b""), "");
}

#[test]
fn utf8_unfinished_character_waits_and_bad_one_does_not() {
    let mut stream = Utf8Stream::default();
    // `\xd0` starts a two-byte character: kept until the next packet.
    assert_eq!(stream.push(b"a\xd0"), "a");
    assert_eq!(stream.push(b"\xbf"), "п");
    // A start byte followed by a non-continuation is bad at once.
    assert_eq!(stream.push(b"\xd0a"), "\u{FFFD}a");
}

#[test]
fn utf8_long_invalid_run_is_linear_and_lossy() {
    let mut stream = Utf8Stream::default();
    // A quadratic decoder re-scans the rest for every bad byte: ~10^12 steps.
    let run = vec![0xffu8; 1_000_000];
    let started = Instant::now();
    let text = stream.push(&run);
    assert_eq!(text.chars().count(), run.len());
    assert!(text.chars().all(|c| c == char::REPLACEMENT_CHARACTER));
    assert_eq!(text, String::from_utf8_lossy(&run));
    assert!(started.elapsed() < Duration::from_secs(5));
    assert_eq!(stream.push(b"ok"), "ok");
}

#[test]
fn settle_wipes_once_after_banner_goes_quiet() {
    let start = Instant::now();
    let mut settle = Settle::new(start);
    settle.output(start + Duration::from_millis(100));
    let due = settle.deadline().unwrap();
    assert_eq!(due, start + Duration::from_millis(100) + QUIET);
    assert!(!settle.fire(due - Duration::from_millis(1)));
    assert!(settle.fire(due));
    assert_eq!(settle.deadline(), None);
    assert!(!settle.fire(due + QUIET));
}

#[test]
fn settle_never_wipes_after_typing() {
    let start = Instant::now();
    let mut settle = Settle::new(start);
    settle.output(start);
    settle.input();
    assert_eq!(settle.deadline(), None);
    assert!(!settle.fire(start + GIVE_UP));
}

#[test]
fn settle_leaves_a_shell_that_keeps_printing() {
    let start = Instant::now();
    let mut settle = Settle::new(start);
    let mut now = start;
    while now < start + GIVE_UP {
        settle.output(now);
        now += Duration::from_millis(100);
    }
    let due = settle.deadline().unwrap();
    assert_eq!(due, start + GIVE_UP);
    assert!(!settle.fire(due));
}

#[test]
fn settle_without_output_does_not_wipe() {
    let start = Instant::now();
    let mut settle = Settle::new(start);
    assert!(!settle.fire(start + GIVE_UP));
}

fn server(id: &str) -> Server {
    Server {
        id: id.into(),
        name: id.into(),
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
fn tabs_keep_one_per_server() {
    let mut tabs = Tabs::default();
    tabs.open(server("a"));
    tabs.open(server("b"));
    tabs.open(server("a"));
    assert_eq!(tabs.open.len(), 2);
    assert_eq!(tabs.active.as_deref(), Some("a"));
}

#[test]
fn closing_active_tab_moves_to_neighbour() {
    let mut tabs = Tabs::default();
    for id in ["a", "b", "c"] {
        tabs.open(server(id));
    }
    tabs.activate("b");
    tabs.close("b");
    assert_eq!(tabs.active.as_deref(), Some("c"));
    tabs.close("c");
    assert_eq!(tabs.active.as_deref(), Some("a"));
    tabs.close("a");
    assert_eq!(tabs.active, None);
    assert!(tabs.is_empty());
}

#[test]
fn panel_shows_on_open_and_hides_after_last_close() {
    let mut tabs = Tabs::default();
    assert!(tabs.hidden);
    tabs.toggle();
    assert!(!tabs.hidden);
    tabs.toggle();
    tabs.open(server("a"));
    assert!(!tabs.hidden);
    tabs.close("a");
    assert!(tabs.hidden);
}

#[test]
fn thread_name_drops_nul_from_a_server_id() {
    assert_eq!(thread_name("shell", "a\0b"), "shell-ab");
}

#[test]
fn shell_with_odd_id_reports_instead_of_panicking() {
    // A NUL in a thread name panics in `Builder::spawn`; the id is from a file.
    let key: crate::metrics::KeySource = Box::new(|| Err(Message::from(Text::AppLocked)));
    let (_shell, mut events) = Shell::start(server("a\0b"), key, 80, 24);
    let event = events.blocking_recv();
    assert_eq!(event, Some(Event::Ended(Some(Text::AppLocked.into()))));
}
