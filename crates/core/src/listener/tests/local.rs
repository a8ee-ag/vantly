//! The Mac listener on real loopback sockets.

use super::{Command, Direction, Event, Listener, Options, Peer, Reach, Update, Updates};
use std::{net::SocketAddr, time::Duration};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::TcpStream,
};
use vantly_i18n::{Message, Text};

const WAIT: Duration = Duration::from_secs(5);

fn options(keep: bool) -> Options {
    Options {
        reach: Reach::Loopback,
        port: 0,
        keep,
    }
}

async fn next(updates: &mut Updates) -> Update {
    tokio::time::timeout(WAIT, updates.recv())
        .await
        .expect("an update in time")
        .expect("the listener is still reporting")
}

async fn event(updates: &mut Updates) -> Event {
    match next(updates).await {
        Update::Event(_, event) => event,
        other => panic!("expected an event, got {other:?}"),
    }
}

async fn listening(updates: &mut Updates) -> SocketAddr {
    match next(updates).await {
        Update::Listening(address) => address,
        other => panic!("expected Listening, got {other:?}"),
    }
}

async fn read_some(client: &mut TcpStream) -> Vec<u8> {
    let mut buffer = [0u8; 64];
    let n = tokio::time::timeout(WAIT, client.read(&mut buffer))
        .await
        .expect("a read in time")
        .expect("a read");
    buffer[..n].to_vec()
}

fn connected(event: &Event) -> &Peer {
    match event {
        Event::Connected(peer) => peer,
        other => panic!("expected Connected, got {other:?}"),
    }
}

#[tokio::test]
async fn a_client_talks_both_ways_and_one_client_ends_it() {
    let (listener, mut updates) = Listener::local(options(false));
    let address = listening(&mut updates).await;
    assert!(address.ip().is_loopback());

    let mut client = TcpStream::connect(address).await.unwrap();
    let peer = connected(&event(&mut updates).await).clone();
    assert_eq!(peer.host, "127.0.0.1");
    assert_eq!(peer.port, client.local_addr().unwrap().port());

    client.write_all(b"hello").await.unwrap();
    assert_eq!(
        event(&mut updates).await,
        Event::Data(Direction::In, b"hello".to_vec())
    );
    listener.send(Command::Send(b"hi\n".to_vec()));
    assert_eq!(read_some(&mut client).await, b"hi\n");
    assert_eq!(
        event(&mut updates).await,
        Event::Data(Direction::Out, b"hi\n".to_vec())
    );

    // Without `keep` the port closed when the first client came in.
    assert!(TcpStream::connect(address).await.is_err());

    drop(client);
    assert_eq!(event(&mut updates).await, Event::Disconnected);
    assert_eq!(next(&mut updates).await, Update::Stopped(None));
}

#[tokio::test]
async fn with_keep_clients_take_turns() {
    let (_listener, mut updates) = Listener::local(options(true));
    let address = listening(&mut updates).await;

    let first = TcpStream::connect(address).await.unwrap();
    let first_port = connected(&event(&mut updates).await).port;
    // The second one is let in by the system and waits its turn.
    let mut second = TcpStream::connect(address).await.unwrap();
    second.write_all(b"queued").await.unwrap();
    assert_eq!(first_port, first.local_addr().unwrap().port());

    drop(first);
    assert_eq!(event(&mut updates).await, Event::Disconnected);
    let second_peer = connected(&event(&mut updates).await).clone();
    assert_eq!(second_peer.port, second.local_addr().unwrap().port());
    assert_eq!(
        event(&mut updates).await,
        Event::Data(Direction::In, b"queued".to_vec())
    );
}

#[tokio::test]
async fn close_disconnects_the_client_and_idle_sends_go_nowhere() {
    let (listener, mut updates) = Listener::local(options(true));
    let address = listening(&mut updates).await;
    // Nobody connected yet: dropped, not kept for whoever comes next.
    listener.send(Command::Send(b"early".to_vec()));

    let mut client = TcpStream::connect(address).await.unwrap();
    connected(&event(&mut updates).await);
    listener.send(Command::Close);
    assert_eq!(event(&mut updates).await, Event::Disconnected);
    // The client sees the end of the stream, and nothing that was sent early.
    assert_eq!(read_some(&mut client).await, b"");

    // `keep`: the next client is served.
    let _next = TcpStream::connect(address).await.unwrap();
    connected(&event(&mut updates).await);
}

#[tokio::test]
async fn a_taken_port_is_reported() {
    let taken = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let port = taken.local_addr().unwrap().port();
    let (_listener, mut updates) = Listener::local(Options {
        port,
        ..options(false)
    });
    assert_eq!(
        next(&mut updates).await,
        Update::Stopped(Some(Message::from(Text::MacPortBusy).with("port", port)))
    );
}

#[tokio::test]
async fn dropping_the_listener_closes_the_port() {
    let (listener, mut updates) = Listener::local(options(true));
    let address = listening(&mut updates).await;
    let mut client = TcpStream::connect(address).await.unwrap();
    connected(&event(&mut updates).await);

    drop(listener);
    // The client is cut off and the port stops taking connections.
    assert_eq!(read_some(&mut client).await, b"");
    let deadline = tokio::time::Instant::now() + WAIT;
    while TcpStream::connect(address).await.is_ok() {
        assert!(tokio::time::Instant::now() < deadline, "port still open");
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
}
