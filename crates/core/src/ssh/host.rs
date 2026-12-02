//! Host key pinning, checked inside the handshake before our key is offered,
//! and the channels a server opens back to us for remote forwards.

use russh::{
    Channel,
    client::{self},
    keys::{Algorithm, EcdsaCurve, HashAlg, PublicKey, PublicKeyOrCertificate},
};
use std::{
    collections::HashSet,
    sync::{Arc, Mutex},
};
use tokio::sync::mpsc;

/// The decision about a host key; pure so it can be tested.
#[derive(Debug, PartialEq, Eq)]
pub enum HostCheck {
    Trusted,
    Unknown,
    Changed,
}

/// A pin is `<algorithm> SHA256:<fingerprint>`; pins saved before the
/// algorithm was kept are a bare fingerprint.
fn split_pin(pin: &str) -> (Option<&str>, &str) {
    match pin.trim().rsplit_once(' ') {
        Some((algorithm, fingerprint)) => (Some(algorithm.trim()), fingerprint),
        None => (None, pin.trim()),
    }
}

/// The fingerprint decides; a pinned algorithm must match too. A bare
/// (old) pin is checked by fingerprint alone, exactly as before.
pub fn check_host(trusted: Option<&str>, seen: &str) -> HostCheck {
    let Some(trusted) = trusted else {
        return HostCheck::Unknown;
    };
    let (pinned_algorithm, pinned) = split_pin(trusted);
    let (seen_algorithm, seen) = split_pin(seen);
    let same_algorithm = pinned_algorithm.is_none_or(|algorithm| Some(algorithm) == seen_algorithm);
    if same_algorithm && !pinned.is_empty() && pinned == seen {
        HostCheck::Trusted
    } else {
        HostCheck::Changed
    }
}

/// What gets pinned for a host key: its algorithm and SHA256 fingerprint.
pub fn host_pin(key: &PublicKey) -> String {
    format!(
        "{} {}",
        key.algorithm().as_str(),
        key.fingerprint(HashAlg::Sha256)
    )
}

/// The key a host presented; for a certificate, the key inside it.
fn plain_key(key: &PublicKeyOrCertificate) -> PublicKey {
    match key {
        PublicKeyOrCertificate::PublicKey { key, .. } => key.clone(),
        PublicKeyOrCertificate::Certificate(cert) => cert.public_key().clone().into(),
    }
}

pub fn fingerprint(key: &PublicKeyOrCertificate) -> String {
    host_pin(&plain_key(key))
}

/// Host key algorithms we accept, best first. No `ssh-rsa`: its signature
/// is SHA-1, which allows chosen-prefix forgeries.
const ACCEPTED: [Algorithm; 6] = [
    Algorithm::Ed25519,
    Algorithm::Ecdsa {
        curve: EcdsaCurve::NistP256,
    },
    Algorithm::Ecdsa {
        curve: EcdsaCurve::NistP384,
    },
    Algorithm::Ecdsa {
        curve: EcdsaCurve::NistP521,
    },
    Algorithm::Rsa {
        hash: Some(HashAlg::Sha512),
    },
    Algorithm::Rsa {
        hash: Some(HashAlg::Sha256),
    },
];

/// What we offer for the host key, the pinned algorithm first: a server
/// with several host keys then shows the one we pinned, so a server that
/// adds an ed25519 key later is not reported as changed.
pub(super) fn host_key_algorithms(pin: Option<&str>) -> Vec<Algorithm> {
    let mut list = Vec::with_capacity(ACCEPTED.len());
    let pinned = pin
        .and_then(|pin| split_pin(pin).0)
        .and_then(|name| Algorithm::new(name).ok());
    match pinned {
        // An RSA host key is pinned as `ssh-rsa`; we ask for its SHA-2 signatures.
        Some(Algorithm::Rsa { .. }) => list.extend_from_slice(&ACCEPTED[4..]),
        Some(algorithm) if ACCEPTED.contains(&algorithm) => list.push(algorithm),
        _ => {}
    }
    for algorithm in ACCEPTED {
        if !list.contains(&algorithm) {
            list.push(algorithm);
        }
    }
    list
}

/// A connection the server opened back to us for a remote (`-R`) forward.
pub struct Forwarded {
    pub channel: Channel<client::Msg>,
    pub port: u32,
    /// Who connected to the server's port, as the server reports it.
    pub peer_host: String,
    pub peer_port: u32,
}

/// Where a tunnel takes the connections a server opens back for `-R`.
///
/// Only ports the tunnel asked the server to listen on are accepted, and only
/// while the queue has room: anything else is refused before it becomes a
/// channel. Without this, the server, or any user on it who can reach a
/// forwarded port, could open channels for any port, without bound.
#[derive(Clone)]
pub struct RemoteForwards {
    ports: Arc<Mutex<HashSet<u32>>>,
    sender: mpsc::Sender<Forwarded>,
}

impl RemoteForwards {
    /// `queue`: accepted connections waiting for the tunnel to take them.
    pub fn new(queue: usize) -> (Self, mpsc::Receiver<Forwarded>) {
        let (sender, receiver) = mpsc::channel(queue.max(1));
        let forwards = Self {
            ports: Arc::default(),
            sender,
        };
        (forwards, receiver)
    }

    /// Before asking the server to listen: its first connection may come at once.
    pub fn allow(&self, port: u16) {
        self.lock().insert(u32::from(port));
    }

    /// The server refused to listen: nothing should come for this port.
    pub fn forbid(&self, port: u16) {
        self.lock().remove(&u32::from(port));
    }

    fn admits(&self, port: u32) -> bool {
        self.lock().contains(&port)
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, HashSet<u32>> {
        self.ports.lock().unwrap_or_else(|p| p.into_inner())
    }
}

pub(super) struct Pinning {
    pub(super) trusted: Option<String>,
    pub(super) seen: Arc<Mutex<Option<String>>>,
    /// The host key itself, once it matched the pin.
    pub(super) accepted: Arc<Mutex<Option<PublicKey>>>,
    /// Only tunnels ask for remote forwards; everyone else refuses them.
    pub(super) forwarded: Option<RemoteForwards>,
}

impl client::Handler for Pinning {
    type Error = russh::Error;

    async fn check_server_key(
        &mut self,
        server_public_key: &PublicKeyOrCertificate,
    ) -> Result<bool, Self::Error> {
        let seen = fingerprint(server_public_key);
        let accepted = check_host(self.trusted.as_deref(), &seen) == HostCheck::Trusted;
        if accepted {
            *self.accepted.lock().unwrap_or_else(|p| p.into_inner()) =
                Some(plain_key(server_public_key));
        }
        *self.seen.lock().unwrap_or_else(|p| p.into_inner()) = Some(seen);
        Ok(accepted)
    }

    async fn server_channel_open_forwarded_tcpip(
        &mut self,
        channel: Channel<client::Msg>,
        _connected_address: &str,
        connected_port: u32,
        originator_address: &str,
        originator_port: u32,
        reply: client::ChannelOpenHandle,
        _session: &mut client::Session,
    ) -> Result<(), Self::Error> {
        // Dropping `reply` refuses the channel.
        let Some(forwards) = &self.forwarded else {
            return Ok(());
        };
        if !forwards.admits(connected_port) {
            return Ok(());
        }
        // Room first, then accept: an accepted channel is never left unserved.
        let Ok(permit) = forwards.sender.try_reserve() else {
            return Ok(());
        };
        reply.accept().await;
        permit.send(Forwarded {
            channel,
            port: connected_port,
            peer_host: originator_address.to_owned(),
            peer_port: originator_port,
        });
        Ok(())
    }
}
