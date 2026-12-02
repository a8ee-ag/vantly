//! A conversation as a classic pcap file for Wireshark.
//!
//! The listener sees a byte stream, not packets, so the file is synthetic:
//! each piece becomes TCP segments (split to fit an IP packet), with a
//! made-up handshake and close around each connection. Addresses, ports,
//! times, directions and bytes are the real ones; checksums are correct, so
//! Wireshark follows the stream without complaints.

use super::{
    Direction, Entry, Event, Peer,
    packet::{ipv4, ipv6, tcp_segment, v6},
};
use std::{
    net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr},
    time::{SystemTime, UNIX_EPOCH},
};

/// Raw IP, no link layer: the version nibble tells IPv4 from IPv6.
const LINKTYPE_RAW: u32 = 101;
const SNAPLEN: u32 = 262_144;
/// Payload per segment, well inside an IPv4 packet's 65 535 bytes.
const SEGMENT: usize = 16 * 1024;
const FIN: u8 = 0x01;
const SYN: u8 = 0x02;
const PSH: u8 = 0x08;
const ACK: u8 = 0x10;
const CLIENT_ISN: u32 = 1_000;
const SERVER_ISN: u32 = 1_000_000;

struct Flow {
    client: SocketAddr,
    server: SocketAddr,
    client_seq: u32,
    server_seq: u32,
}

struct Capture {
    out: Vec<u8>,
    local: SocketAddr,
    ip_id: u16,
    flow: Option<Flow>,
}

/// `local`: the address the listener accepted on (its port is the server
/// port in the file).
pub fn to_pcap<'a>(entries: impl IntoIterator<Item = &'a Entry>, local: SocketAddr) -> Vec<u8> {
    let mut capture = Capture {
        out: global_header(),
        local,
        ip_id: 0,
        flow: None,
    };
    for entry in entries {
        match &entry.event {
            Event::Connected(peer) => {
                capture.close(entry.at);
                capture.open(entry.at, Some(peer));
            }
            Event::Data(direction, bytes) => capture.data(entry.at, *direction, bytes),
            Event::Disconnected => capture.close(entry.at),
        }
    }
    capture.out
}

fn global_header() -> Vec<u8> {
    let mut header = Vec::with_capacity(24);
    header.extend(0xa1b2_c3d4u32.to_le_bytes());
    header.extend(2u16.to_le_bytes());
    header.extend(4u16.to_le_bytes());
    header.extend(0i32.to_le_bytes());
    header.extend(0u32.to_le_bytes());
    header.extend(SNAPLEN.to_le_bytes());
    header.extend(LINKTYPE_RAW.to_le_bytes());
    header
}

impl Capture {
    /// A handshake for a client we saw connect; data with no connection in
    /// view (its start was dropped) gets a flow without one.
    fn open(&mut self, at: SystemTime, peer: Option<&Peer>) {
        let local = self.local.ip();
        let peer_ip = peer
            .and_then(|p| p.host.parse::<IpAddr>().ok())
            .unwrap_or(match local {
                IpAddr::V4(_) => IpAddr::V4(Ipv4Addr::UNSPECIFIED),
                IpAddr::V6(_) => IpAddr::V6(Ipv6Addr::UNSPECIFIED),
            });
        let (client_ip, server_ip) = same_family(peer_ip, local);
        let client = SocketAddr::new(client_ip, peer.map_or(0, |p| p.port));
        let server = SocketAddr::new(server_ip, self.local.port());
        if peer.is_some() {
            self.packet(at, client, server, CLIENT_ISN, 0, SYN, &[]);
            self.packet(
                at,
                server,
                client,
                SERVER_ISN,
                CLIENT_ISN + 1,
                SYN | ACK,
                &[],
            );
            self.packet(at, client, server, CLIENT_ISN + 1, SERVER_ISN + 1, ACK, &[]);
        }
        self.flow = Some(Flow {
            client,
            server,
            client_seq: CLIENT_ISN + 1,
            server_seq: SERVER_ISN + 1,
        });
    }

    fn data(&mut self, at: SystemTime, direction: Direction, bytes: &[u8]) {
        if self.flow.is_none() {
            self.open(at, None);
        }
        for segment in bytes.chunks(SEGMENT) {
            let Some(flow) = self.flow.as_mut() else {
                return;
            };
            let length = segment.len() as u32;
            let (from, to, seq, ack) = match direction {
                Direction::In => {
                    let seq = flow.client_seq;
                    flow.client_seq = seq.wrapping_add(length);
                    (flow.client, flow.server, seq, flow.server_seq)
                }
                Direction::Out => {
                    let seq = flow.server_seq;
                    flow.server_seq = seq.wrapping_add(length);
                    (flow.server, flow.client, seq, flow.client_seq)
                }
            };
            self.packet(at, from, to, seq, ack, PSH | ACK, segment);
        }
    }

    fn close(&mut self, at: SystemTime) {
        let Some(flow) = self.flow.take() else {
            return;
        };
        let (c, s) = (flow.client_seq, flow.server_seq);
        self.packet(at, flow.client, flow.server, c, s, FIN | ACK, &[]);
        self.packet(
            at,
            flow.server,
            flow.client,
            s,
            c.wrapping_add(1),
            FIN | ACK,
            &[],
        );
        let (c, s) = (c.wrapping_add(1), s.wrapping_add(1));
        self.packet(at, flow.client, flow.server, c, s, ACK, &[]);
    }

    #[allow(clippy::too_many_arguments)]
    fn packet(
        &mut self,
        at: SystemTime,
        from: SocketAddr,
        to: SocketAddr,
        seq: u32,
        ack: u32,
        flags: u8,
        payload: &[u8],
    ) {
        let tcp = tcp_segment(from, to, seq, ack, flags, payload);
        let ip = match (from.ip(), to.ip()) {
            (IpAddr::V4(src), IpAddr::V4(dst)) => {
                self.ip_id = self.ip_id.wrapping_add(1);
                ipv4(src, dst, self.ip_id, &tcp)
            }
            (src, dst) => ipv6(v6(src), v6(dst), &tcp),
        };
        let (secs, micros) = at
            .duration_since(UNIX_EPOCH)
            .map(|since| (since.as_secs() as u32, since.subsec_micros()))
            .unwrap_or((0, 0));
        self.out.extend(secs.to_le_bytes());
        self.out.extend(micros.to_le_bytes());
        self.out.extend((ip.len() as u32).to_le_bytes());
        self.out.extend((ip.len() as u32).to_le_bytes());
        self.out.extend(ip);
    }
}

/// Both ends in one family: an IPv4 address next to an IPv6 one is written
/// as IPv4-mapped IPv6.
fn same_family(peer: IpAddr, local: IpAddr) -> (IpAddr, IpAddr) {
    match (peer, local) {
        (IpAddr::V4(p), IpAddr::V6(_)) => (IpAddr::V6(p.to_ipv6_mapped()), local),
        (IpAddr::V6(_), IpAddr::V4(l)) => (peer, IpAddr::V6(l.to_ipv6_mapped())),
        _ => (peer, local),
    }
}
