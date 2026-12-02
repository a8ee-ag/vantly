use super::{PAGE, Selection, newest, piece_at, protocol, shown, slice};
use crate::{
    listener::{Conversation, Direction, Event, Peer, Protocol},
    settings::ByteView,
};
use std::time::UNIX_EPOCH;

fn talk() -> Conversation {
    let mut talk = Conversation::default();
    let peer = Peer {
        host: "10.0.0.5".into(),
        port: 1,
    };
    talk.push(UNIX_EPOCH, Event::Connected(peer.clone()));
    talk.push(
        UNIX_EPOCH,
        Event::Data(Direction::In, b"GET / HTTP/1.1\r\n".to_vec()),
    );
    talk.push(
        UNIX_EPOCH,
        Event::Data(Direction::In, b"Host: x\r\n\r\n".to_vec()),
    );
    talk.push(
        UNIX_EPOCH,
        Event::Data(Direction::Out, vec![b'z'; PAGE + 10]),
    );
    talk.push(UNIX_EPOCH, Event::Disconnected);
    talk.push(UNIX_EPOCH, Event::Connected(peer));
    talk.push(
        UNIX_EPOCH,
        Event::Data(Direction::In, b"SSH-2.0-x\r\n".to_vec()),
    );
    talk
}

#[test]
fn a_piece_pages_from_its_start() {
    let talk = talk();
    assert_eq!(newest(&talk), Some(6));
    let first = shown(&talk, ByteView::Chunks, Some(3), None);
    assert_eq!((first.source, first.total), (Some(3), PAGE + 10));
    assert_eq!((first.page, first.pages, first.base), (0, 2, 0));
    assert_eq!(first.bytes.len(), PAGE);
    assert_eq!(first.bytes[0], (b'z', None));
    let second = shown(&talk, ByteView::Chunks, Some(3), Some(1));
    assert_eq!((second.base, second.bytes.len()), (PAGE, 10));
    // A page past the end shows the last one.
    assert_eq!(shown(&talk, ByteView::Chunks, Some(3), Some(9)).page, 1);
    // A connect line or a dropped piece shows nothing.
    assert!(
        shown(&talk, ByteView::Chunks, Some(0), None)
            .bytes
            .is_empty()
    );
    assert!(shown(&talk, ByteView::Chunks, None, None).bytes.is_empty());
}

#[test]
fn the_stream_opens_on_its_last_page() {
    let talk = talk();
    let stream = shown(&talk, ByteView::Stream, None, None);
    assert_eq!(stream.source, None);
    assert_eq!(stream.total, 16 + 11 + PAGE + 10 + 11);
    assert_eq!(stream.page, stream.pages - 1);
    assert_eq!(stream.bytes.last(), Some(&(b'\n', Some(Direction::In))));
    let start = slice(&talk, None, 14, 4);
    assert_eq!(
        start,
        [
            (b'\r', Some(Direction::In)),
            (b'\n', Some(Direction::In)),
            (b'H', Some(Direction::In)),
            (b'o', Some(Direction::In)),
        ]
    );
}

#[test]
fn selections_read_either_way() {
    let backwards = Selection {
        source: None,
        anchor: 9,
        head: 3,
    };
    assert_eq!(backwards.range(), (3, 9));
    assert_eq!(Selection::at(Some(1), 4).range(), (4, 4));
}

#[test]
fn every_piece_of_a_connection_shares_its_protocol() {
    let talk = talk();
    // The second request piece alone says nothing; its connection does.
    assert_eq!(protocol(&talk, Some(2)), Some(Protocol::HttpRequest));
    assert_eq!(protocol(&talk, Some(6)), Some(Protocol::Ssh));
    assert_eq!(protocol(&talk, Some(3)), None);
    assert_eq!(protocol(&talk, Some(0)), None);
}

#[test]
fn a_stream_offset_finds_its_piece() {
    let talk = talk();
    assert_eq!(piece_at(&talk, 0), Some(1));
    assert_eq!(piece_at(&talk, 16), Some(2));
    assert_eq!(piece_at(&talk, 27), Some(3));
    assert_eq!(piece_at(&talk, 16 + 11 + PAGE + 10), Some(6));
    assert_eq!(piece_at(&talk, 1_000_000), None);
}
