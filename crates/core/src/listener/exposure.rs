//! Where sshd really opened a remote listener's port. sshd answers "yes" to
//! a forward on 0.0.0.0 even when `GatewayPorts` makes it listen on loopback
//! only, so the server's own socket list is read (read-only) to find out.

use std::net::IpAddr;

/// Lists listening TCP sockets; `netstat` where `ss` is missing (busybox).
pub const SOCKETS_COMMAND: &str = "ss -ltnH 2>/dev/null || netstat -ltn 2>/dev/null";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Exposure {
    /// Reachable from other machines (the server's firewall still applies).
    Everywhere,
    /// Only from the server itself: sshd fell back to loopback.
    LoopbackOnly,
    /// The port was not in the list, or the list could not be read.
    Unknown,
}

/// From `ss -ltn` or `netstat -ltn` output: the local address column is the
/// first one ending in `:port` (the peer column ends in `:*`).
pub fn exposure(output: &str, port: u16) -> Exposure {
    let suffix = format!(":{port}");
    let mut found = Exposure::Unknown;
    for line in output.lines() {
        let Some(local) = line.split_whitespace().find(|w| w.ends_with(&suffix)) else {
            continue;
        };
        let host = &local[..local.len() - suffix.len()];
        if is_loopback(host) {
            found = Exposure::LoopbackOnly;
        } else {
            // Any socket on a real or wildcard address is reachable.
            return Exposure::Everywhere;
        }
    }
    found
}

/// `127.0.0.1`, `[::1]`, `127.0.0.1%lo`, `[::ffff:127.0.0.1]`.
fn is_loopback(host: &str) -> bool {
    let host = host.trim_start_matches('[').trim_end_matches(']');
    let host = host.split('%').next().unwrap_or(host);
    match host.parse::<IpAddr>() {
        Ok(IpAddr::V4(ip)) => ip.is_loopback(),
        Ok(IpAddr::V6(ip)) => {
            ip.is_loopback() || ip.to_ipv4_mapped().is_some_and(|v4| v4.is_loopback())
        }
        // `*` and anything unreadable: not proven to be loopback.
        Err(_) => false,
    }
}
