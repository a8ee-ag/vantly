use super::{Conversation, Direction, Event, Peer, pieces, stream_len, window};
use std::time::UNIX_EPOCH;

fn talk() -> Conversation {
    let mut talk = Conversation::default();
    talk.push(
        UNIX_EPOCH,
        Event::Connected(Peer {
            host: "10.0.0.5".into(),
            port: 1,
        }),
    );
    talk.push(UNIX_EPOCH, Event::Data(Direction::In, b"abc".to_vec()));
    talk.push(UNIX_EPOCH, Event::Data(Direction::Out, b"XY".to_vec()));
    talk.push(UNIX_EPOCH, Event::Disconnected);
    talk.push(UNIX_EPOCH, Event::Data(Direction::In, b"defg".to_vec()));
    talk
}

#[test]
fn data_entries_line_up_one_after_another() {
    let talk = talk();
    let pieces = pieces(talk.entries());
    let places: Vec<(u64, usize, usize)> = pieces
        .iter()
        .map(|p| (p.entry, p.offset, p.bytes.len()))
        .collect();
    // Connect and disconnect lines take no room in the stream.
    assert_eq!(places, [(1, 0, 3), (2, 3, 2), (4, 5, 4)]);
    assert_eq!(stream_len(&pieces), 9);
    assert_eq!(stream_len(&[]), 0);
}

#[test]
fn a_window_crosses_pieces_and_keeps_directions() {
    let talk = talk();
    let pieces = pieces(talk.entries());
    let (i, o) = (Direction::In, Direction::Out);
    assert_eq!(
        window(&pieces, 2, 4),
        [(b'c', i), (b'X', o), (b'Y', o), (b'd', i)]
    );
    assert_eq!(window(&pieces, 0, 100).len(), 9);
    assert_eq!(window(&pieces, 7, 100), [(b'f', i), (b'g', i)]);
    assert!(window(&pieces, 9, 4).is_empty());
    assert!(window(&pieces, 50, 4).is_empty());
    assert!(window(&pieces, 0, 0).is_empty());
}
