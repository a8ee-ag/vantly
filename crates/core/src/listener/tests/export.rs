use super::{Conversation, Direction, Event, Peer, to_bin, to_pcap, to_text};
use std::{
    net::SocketAddr,
    time::{Duration, UNIX_EPOCH},
};
use vantly_i18n::Language;

fn talk(peer_host: &str) -> Conversation {
    let mut talk = Conversation::default();
    let at = UNIX_EPOCH + Duration::from_micros(1_000_000_000_233_456);
    talk.push(
        at,
        Event::Connected(Peer {
            host: peer_host.into(),
            port: 51234,
        }),
    );
    talk.push(
        at,
        Event::Data(Direction::In, b"GET / HTTP/1.1\r\n\r\n".to_vec()),
    );
    talk.push(
        at,
        Event::Data(Direction::Out, b"HTTP/1.1 200 OK\r\n\r\n".to_vec()),
    );
    talk.push(at, Event::Disconnected);
    talk
}

#[test]
fn the_text_log_has_times_directions_and_dumps() {
    let english = to_text(
        talk("10.0.0.5").entries(),
        Default::default(),
        Language::English,
    );
    let lines: Vec<&str> = english.lines().collect();
    assert_eq!(
        lines[0],
        "2001-09-09 01:46:40.233 UTC  » connected 10.0.0.5:51234"
    );
    assert_eq!(lines[1], "2001-09-09 01:46:40.233 UTC  ← received 18 B");
    assert!(lines[2].starts_with("00000000  47 45 54 20"));
    assert!(english.contains("→ sent 19 B"));
    assert!(english.trim_end().ends_with("« disconnected"));

    let russian = to_text(
        talk("10.0.0.5").entries(),
        Default::default(),
        Language::Russian,
    );
    assert!(russian.contains("← пришло 18 Б"));
}

#[test]
fn a_cut_log_says_so_first() {
    let mut cut = Conversation::with_limits(20, 100);
    for piece in [
        b"0123456789".to_vec(),
        b"abcdefghij".to_vec(),
        b"XYZ".to_vec(),
    ] {
        cut.push(UNIX_EPOCH, Event::Data(Direction::In, piece));
    }
    let text = to_text(cut.entries(), cut.dropped(), Language::English);
    assert!(text.starts_with("# The start of the conversation was not kept"));
    assert!(text.contains("1 pieces, 10 bytes dropped"));
}

#[test]
fn raw_export_joins_one_side() {
    let talk = talk("10.0.0.5");
    assert_eq!(
        to_bin(talk.entries(), Direction::In),
        b"GET / HTTP/1.1\r\n\r\n"
    );
    assert_eq!(
        to_bin(talk.entries(), Direction::Out),
        b"HTTP/1.1 200 OK\r\n\r\n"
    );
}

/// One record of the capture, read back independently of the writer.
struct Packet {
    secs: u32,
    micros: u32,
    ip: Vec<u8>,
}

impl Packet {
    fn version(&self) -> u8 {
        self.ip[0] >> 4
    }

    fn tcp(&self) -> &[u8] {
        let header = if self.version() == 4 { 20 } else { 40 };
        &self.ip[header..]
    }

    fn flags(&self) -> u8 {
        self.tcp()[13]
    }

    fn seq(&self) -> u32 {
        u32::from_be_bytes(self.tcp()[4..8].try_into().unwrap())
    }

    fn ack(&self) -> u32 {
        u32::from_be_bytes(self.tcp()[8..12].try_into().unwrap())
    }

    fn ports(&self) -> (u16, u16) {
        let tcp = self.tcp();
        (
            u16::from_be_bytes([tcp[0], tcp[1]]),
            u16::from_be_bytes([tcp[2], tcp[3]]),
        )
    }

    fn payload(&self) -> &[u8] {
        &self.tcp()[20..]
    }
}

fn records(file: &[u8]) -> Vec<Packet> {
    assert_eq!(
        &file[..4],
        &[0xd4, 0xc3, 0xb2, 0xa1],
        "little-endian µs magic"
    );
    assert_eq!(&file[4..8], &[2, 0, 4, 0], "version 2.4");
    assert_eq!(&file[20..24], &101u32.to_le_bytes(), "LINKTYPE_RAW");
    let mut packets = Vec::new();
    let mut at = 24;
    while at < file.len() {
        let word = |i: usize| u32::from_le_bytes(file[at + i..at + i + 4].try_into().unwrap());
        let (secs, micros, length, original) = (word(0), word(4), word(8), word(12));
        assert_eq!(length, original);
        let ip = file[at + 16..at + 16 + length as usize].to_vec();
        packets.push(Packet { secs, micros, ip });
        at += 16 + length as usize;
    }
    assert_eq!(at, file.len());
    packets
}

fn ones_complement(parts: &[&[u8]]) -> u16 {
    let mut sum = 0u32;
    for byte_pair in parts.concat().chunks(2) {
        sum += u32::from(byte_pair[0]) << 8 | u32::from(*byte_pair.get(1).unwrap_or(&0));
    }
    while sum > 0xffff {
        sum = (sum & 0xffff) + (sum >> 16);
    }
    sum as u16
}

/// A correct checksum makes the one's-complement sum all ones.
fn assert_checksums(packet: &Packet) {
    let ip = &packet.ip;
    let pseudo = if packet.version() == 4 {
        assert_eq!(ones_complement(&[&ip[..20]]), 0xffff, "IPv4 header");
        assert_eq!(usize::from(u16::from_be_bytes([ip[2], ip[3]])), ip.len());
        [
            &ip[12..20],
            &[0, 6],
            &(packet.tcp().len() as u16).to_be_bytes(),
        ]
        .concat()
    } else {
        assert_eq!(
            usize::from(u16::from_be_bytes([ip[4], ip[5]])),
            ip.len() - 40
        );
        [
            &ip[8..40],
            &(packet.tcp().len() as u32).to_be_bytes()[..],
            &[0, 0, 0, 6],
        ]
        .concat()
    };
    assert_eq!(ones_complement(&[&pseudo, packet.tcp()]), 0xffff, "TCP");
}

const SYN: u8 = 0x02;
const ACK: u8 = 0x10;
const PSH_ACK: u8 = 0x18;
const FIN_ACK: u8 = 0x11;

#[test]
fn the_capture_is_a_valid_tcp_conversation() {
    let local: SocketAddr = "127.0.0.1:9000".parse().unwrap();
    let packets = records(&to_pcap(talk("10.0.0.5").entries(), local));
    let flags: Vec<u8> = packets.iter().map(Packet::flags).collect();
    assert_eq!(
        flags,
        [SYN, SYN | ACK, ACK, PSH_ACK, PSH_ACK, FIN_ACK, FIN_ACK, ACK]
    );
    for packet in &packets {
        assert_eq!(packet.version(), 4);
        assert_checksums(packet);
        assert_eq!((packet.secs, packet.micros), (1_000_000_000, 233_456));
    }
    // The client's request goes to the listener's port, the reply back.
    assert_eq!(packets[3].ports(), (51234, 9000));
    assert_eq!(&packets[3].ip[12..16], &[10, 0, 0, 5]);
    assert_eq!(packets[4].ports(), (9000, 51234));
    assert_eq!(packets[3].payload(), b"GET / HTTP/1.1\r\n\r\n");
    assert_eq!(packets[4].payload(), b"HTTP/1.1 200 OK\r\n\r\n");
    // Sequence numbers continue across the handshake, data and close.
    assert_eq!(packets[3].seq(), packets[0].seq() + 1);
    assert_eq!(packets[4].seq(), packets[1].seq() + 1);
    assert_eq!(packets[4].ack(), packets[3].seq() + 18);
    assert_eq!(packets[5].seq(), packets[3].seq() + 18);
    assert_eq!(packets[6].seq(), packets[4].seq() + 19);
}

#[test]
fn large_pieces_split_and_ipv6_peers_are_mapped() {
    let local: SocketAddr = "127.0.0.1:9000".parse().unwrap();
    let mut talk = talk("2001:db8::7");
    let big: Vec<u8> = (0..40_000u32).map(|i| i as u8).collect();
    talk.push(
        UNIX_EPOCH,
        Event::Connected(Peer {
            host: "2001:db8::9".into(),
            port: 1,
        }),
    );
    talk.push(UNIX_EPOCH, Event::Data(Direction::In, big.clone()));
    let packets = records(&to_pcap(talk.entries(), local));
    for packet in &packets {
        assert_eq!(packet.version(), 6);
        assert_checksums(packet);
    }
    // The IPv4 listener becomes ::ffff:127.0.0.1 next to an IPv6 client.
    let mut mapped = [0u8; 16];
    mapped[10..12].copy_from_slice(&[0xff, 0xff]);
    mapped[12..].copy_from_slice(&[127, 0, 0, 1]);
    assert_eq!(&packets[3].ip[24..40], &mapped);

    // The second client arrives after the first was closed; its 40 000
    // bytes come in three segments, in order.
    let last: Vec<&Packet> = packets
        .iter()
        .filter(|p| p.flags() == PSH_ACK && p.ports() == (1, 9000))
        .collect();
    assert_eq!(last.len(), 3);
    let joined: Vec<u8> = last.iter().flat_map(|p| p.payload().to_vec()).collect();
    assert_eq!(joined, big);
    assert_eq!(
        last[1].seq(),
        last[0].seq() + last[0].payload().len() as u32
    );
}

#[test]
fn data_without_a_connection_in_view_still_exports() {
    let mut cut = Conversation::default();
    cut.push(UNIX_EPOCH, Event::Data(Direction::In, b"tail".to_vec()));
    let packets = records(&to_pcap(cut.entries(), "127.0.0.1:9000".parse().unwrap()));
    assert_eq!(packets.len(), 1);
    assert_eq!(packets[0].payload(), b"tail");
    assert_checksums(&packets[0]);
}
