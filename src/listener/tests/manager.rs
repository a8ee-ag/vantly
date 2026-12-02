use super::{Place, Status, Tab, apply};
use crate::listener::{Conversation, Direction, Event, Exposure, Options, Peer, Reach, Update};
use std::time::UNIX_EPOCH;

fn tab() -> Tab {
    Tab {
        id: 1,
        place: Place::Mac,
        options: Options {
            reach: Reach::Loopback,
            port: 9000,
            keep: true,
        },
        status: Status::Starting,
        exposure: None,
        client: None,
        address: None,
        opened: None,
        talk: Conversation::default(),
        unread: false,
    }
}

fn peer() -> Peer {
    Peer {
        host: "10.0.0.5".into(),
        port: 51234,
    }
}

#[test]
fn updates_move_the_tab_through_its_states() {
    let mut tab = tab();
    let address = "127.0.0.1:9000".parse().unwrap();
    apply(&mut tab, Update::Listening(address), true);
    assert!(matches!(tab.status, Status::Open(a, _) if a == address));
    assert_eq!(tab.address, Some(address));
    let first = tab.opened;
    assert!(first.is_some());
    // Listening again (a restart) keeps the first time: old lines keep theirs.
    apply(&mut tab, Update::Listening(address), true);
    assert_eq!(tab.opened, first);

    apply(&mut tab, Update::Exposure(Exposure::LoopbackOnly), true);
    assert_eq!(tab.exposure, Some(Exposure::LoopbackOnly));

    apply(
        &mut tab,
        Update::Event(UNIX_EPOCH, Event::Connected(peer())),
        true,
    );
    assert_eq!(tab.client, Some(peer()));
    apply(
        &mut tab,
        Update::Event(UNIX_EPOCH, Event::Disconnected),
        true,
    );
    assert_eq!(tab.client, None);
    assert_eq!(tab.talk.len(), 2);

    apply(
        &mut tab,
        Update::Event(UNIX_EPOCH, Event::Connected(peer())),
        true,
    );
    apply(&mut tab, Update::Stopped(None), true);
    // A stopped listener has nobody connected, whatever came last.
    assert_eq!(tab.status, Status::Stopped(None));
    assert_eq!(tab.client, None);
}

#[test]
fn data_in_a_hidden_tab_marks_it_unread() {
    let mut tab = tab();
    let data = || Update::Event(UNIX_EPOCH, Event::Data(Direction::In, b"x".to_vec()));
    apply(
        &mut tab,
        Update::Event(UNIX_EPOCH, Event::Connected(peer())),
        false,
    );
    // Connecting alone is not "new data".
    assert!(!tab.unread);
    apply(&mut tab, data(), true);
    assert!(!tab.unread);
    apply(&mut tab, data(), false);
    assert!(tab.unread);
}
