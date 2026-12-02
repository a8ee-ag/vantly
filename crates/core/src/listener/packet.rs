//! IPv4/IPv6 packets with a TCP segment inside, checksums included; the
//! pieces `pcap.rs` writes.

use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr};

pub(super) fn v6(ip: IpAddr) -> Ipv6Addr {
    match ip {
        IpAddr::V4(v4) => v4.to_ipv6_mapped(),
        IpAddr::V6(v6) => v6,
    }
}

pub(super) fn tcp_segment(
    from: SocketAddr,
    to: SocketAddr,
    seq: u32,
    ack: u32,
    flags: u8,
    payload: &[u8],
) -> Vec<u8> {
    let mut segment = Vec::with_capacity(20 + payload.len());
    segment.extend(from.port().to_be_bytes());
    segment.extend(to.port().to_be_bytes());
    segment.extend(seq.to_be_bytes());
    segment.extend(ack.to_be_bytes());
    segment.push(5 << 4); // header length: 5 words, no options
    segment.push(flags);
    segment.extend(65_535u16.to_be_bytes()); // window
    segment.extend([0, 0, 0, 0]); // checksum (filled below), urgent pointer
    segment.extend_from_slice(payload);
    let mut pseudo = Vec::with_capacity(40);
    match (from.ip(), to.ip()) {
        (IpAddr::V4(src), IpAddr::V4(dst)) => {
            pseudo.extend(src.octets());
            pseudo.extend(dst.octets());
            pseudo.extend([0, 6]);
            pseudo.extend((segment.len() as u16).to_be_bytes());
        }
        (src, dst) => {
            pseudo.extend(v6(src).octets());
            pseudo.extend(v6(dst).octets());
            pseudo.extend((segment.len() as u32).to_be_bytes());
            pseudo.extend([0, 0, 0, 6]);
        }
    }
    let sum = checksum(&[&pseudo, &segment]);
    segment[16..18].copy_from_slice(&sum.to_be_bytes());
    segment
}

pub(super) fn ipv4(src: Ipv4Addr, dst: Ipv4Addr, id: u16, tcp: &[u8]) -> Vec<u8> {
    let mut packet = Vec::with_capacity(20 + tcp.len());
    packet.extend([0x45, 0]); // version 4, 5-word header; no TOS
    packet.extend(((20 + tcp.len()) as u16).to_be_bytes());
    packet.extend(id.to_be_bytes());
    packet.extend([0x40, 0]); // don't fragment
    packet.extend([64, 6]); // TTL, TCP
    packet.extend([0, 0]); // checksum, filled below
    packet.extend(src.octets());
    packet.extend(dst.octets());
    let sum = checksum(&[&packet]);
    packet[10..12].copy_from_slice(&sum.to_be_bytes());
    packet.extend_from_slice(tcp);
    packet
}

pub(super) fn ipv6(src: Ipv6Addr, dst: Ipv6Addr, tcp: &[u8]) -> Vec<u8> {
    let mut packet = Vec::with_capacity(40 + tcp.len());
    packet.extend([0x60, 0, 0, 0]); // version 6, no class or flow label
    packet.extend((tcp.len() as u16).to_be_bytes());
    packet.extend([6, 64]); // next header TCP, hop limit
    packet.extend(src.octets());
    packet.extend(dst.octets());
    packet.extend_from_slice(tcp);
    packet
}

/// The Internet checksum over the parts in order. Every part but the last
/// has an even length here (pseudo headers are 12 or 40 bytes).
fn checksum(parts: &[&[u8]]) -> u16 {
    let mut sum = 0u64;
    for part in parts {
        for pair in part.chunks(2) {
            sum += u64::from(u16::from_be_bytes([pair[0], *pair.get(1).unwrap_or(&0)]));
        }
    }
    while sum >> 16 != 0 {
        sum = (sum & 0xffff) + (sum >> 16);
    }
    !(sum as u16)
}
