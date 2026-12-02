use super::{Conversation, Direction, Dropped, Event, MAX_CHUNK, Peer};
use std::time::{Duration, UNIX_EPOCH};

fn data(direction: Direction, size: usize) -> Event {
    Event::Data(direction, vec![7; size])
}

fn peer() -> Peer {
    Peer {
        host: "10.0.0.5".into(),
        port: 51234,
    }
}

#[test]
fn events_keep_their_order_and_ids_only_grow() {
    let mut talk = Conversation::default();
    let at = UNIX_EPOCH + Duration::from_secs(5);
    talk.push(at, Event::Connected(peer()));
    talk.push(at, data(Direction::In, 3));
    talk.push(at, data(Direction::Out, 2));
    talk.push(at, Event::Disconnected);
    let ids: Vec<u64> = talk.entries().map(|e| e.id).collect();
    assert_eq!(ids, [0, 1, 2, 3]);
    assert_eq!(talk.bytes(), 5);
    assert_eq!(
        talk.get(2).map(|e| &e.event),
        Some(&data(Direction::Out, 2))
    );

    talk.clear();
    assert!(talk.is_empty());
    talk.push(at, data(Direction::In, 1));
    // A cleared screen never sees an old key again.
    assert_eq!(talk.entries().next().map(|e| e.id), Some(4));
}

#[test]
fn large_data_is_split_and_empty_data_is_not_kept() {
    let mut talk = Conversation::default();
    talk.push(UNIX_EPOCH, data(Direction::In, MAX_CHUNK * 2 + 10));
    talk.push(UNIX_EPOCH, data(Direction::Out, 0));
    let sizes: Vec<usize> = talk
        .entries()
        .map(|e| match &e.event {
            Event::Data(_, bytes) => bytes.len(),
            _ => 0,
        })
        .collect();
    assert_eq!(sizes, [MAX_CHUNK, MAX_CHUNK, 10]);
}

#[test]
fn the_budget_drops_the_oldest_entries_and_counts_them() {
    let mut talk = Conversation::with_limits(10, 100);
    talk.push(UNIX_EPOCH, Event::Connected(peer()));
    talk.push(UNIX_EPOCH, data(Direction::In, 4));
    talk.push(UNIX_EPOCH, data(Direction::In, 4));
    talk.push(UNIX_EPOCH, data(Direction::Out, 4));
    // 12 bytes > 10: the connect line and the first piece go.
    assert_eq!(talk.bytes(), 8);
    assert_eq!(
        talk.dropped(),
        Dropped {
            entries: 2,
            bytes: 4
        }
    );
    assert_eq!(talk.entries().next().map(|e| e.id), Some(2));
    assert!(talk.get(0).is_none());

    let mut few = Conversation::with_limits(1_000, 2);
    for _ in 0..5 {
        few.push(UNIX_EPOCH, data(Direction::In, 1));
    }
    assert_eq!(few.len(), 2);
    assert_eq!(few.dropped().entries, 3);
}

#[test]
fn the_newest_entry_stays_even_over_the_limit() {
    let mut talk = Conversation::with_limits(3, 100);
    talk.push(UNIX_EPOCH, data(Direction::In, 2));
    talk.push(UNIX_EPOCH, data(Direction::In, 50));
    assert_eq!(talk.len(), 1);
    assert_eq!(talk.bytes(), 50);
}

#[test]
fn peers_print_like_socket_addresses() {
    assert_eq!(peer().to_string(), "10.0.0.5:51234");
    let v6 = Peer {
        host: "::1".into(),
        port: 80,
    };
    assert_eq!(v6.to_string(), "[::1]:80");
}
