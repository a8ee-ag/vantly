use super::{
    Event,
    views::{BATCH, FromPage, batch, link_target},
};

#[test]
fn waiting_output_is_joined_and_other_events_keep_their_turn() {
    let (sender, mut events) = tokio::sync::mpsc::channel(32);
    for piece in ["b", "c"] {
        sender.try_send(Event::Output(piece.into())).unwrap();
    }
    sender.try_send(Event::Ended(None)).unwrap();
    sender.try_send(Event::Output("late".into())).unwrap();

    let (data, next) = batch("a".into(), &mut events);
    assert_eq!(data, "abc");
    // The end is not swallowed into the batch, and what follows it waits.
    assert_eq!(next, Some(Event::Ended(None)));
    assert_eq!(events.try_recv().unwrap(), Event::Output("late".into()));
}

#[test]
fn a_batch_stops_at_its_size() {
    let (sender, mut events) = tokio::sync::mpsc::channel(32);
    sender.try_send(Event::Output("x".repeat(BATCH))).unwrap();
    sender.try_send(Event::Output("y".into())).unwrap();
    let (data, next) = batch("x".into(), &mut events);
    assert_eq!(data.len(), BATCH + 1);
    assert_eq!(next, None);
    assert_eq!(events.try_recv().unwrap(), Event::Output("y".into()));
}

#[test]
fn binary_input_keeps_bytes_above_127() {
    // A legacy mouse report: ESC [ M then bytes offset by 32, here past 127.
    let json = r#"{"type":"binary","data":[27,91,77,32,200,255]}"#;
    let message: FromPage = serde_json::from_str(json).unwrap();
    assert_eq!(
        message,
        FromPage::Binary {
            data: vec![27, 91, 77, 32, 200, 255]
        }
    );
    // Not a byte: refused, never truncated.
    assert!(serde_json::from_str::<FromPage>(r#"{"type":"binary","data":[256]}"#).is_err());
}

#[test]
fn only_http_links_are_opened() {
    for good in [
        "https://example.com",
        "HTTPS://Example.com/a?b=c#d",
        "http://10.0.0.1:8080/",
    ] {
        assert_eq!(link_target(good), Some(good), "{good}");
    }
    for bad in [
        "javascript:alert(1)",
        "file:///etc/passwd",
        "vscode://open",
        "https://",
        "https:///path",
        "https://exa mple.com",
        "https://example.com/\n",
        "data:text/html,x",
        "",
    ] {
        assert_eq!(link_target(bad), None, "{bad}");
    }
    let long = format!("https://example.com/{}", "a".repeat(3000));
    assert_eq!(link_target(&long), None);
}
