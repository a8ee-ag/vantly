//! One SSH connection to a server: key-only sign-in through the signer,
//! commands, a shell, and channels for port forwarding.

use super::{
    HostCheck, Output, RemoteForwards, SshError, check_host,
    host::{Pinning, host_key_algorithms},
    output::collect,
};
use crate::servers::Server;
use russh::{
    Channel, Preferred,
    client::{self, Handle},
    keys::HashAlg,
};
use std::{
    sync::{Arc, Mutex},
    time::Duration,
};
use vantly_secrets::KeySigner;

const CONNECT_TIMEOUT: Duration = Duration::from_secs(10);
const COMMAND_TIMEOUT: Duration = Duration::from_secs(20);
/// Closing an abandoned channel is best effort; a dead connection may never answer.
const CLOSE_TIMEOUT: Duration = Duration::from_secs(2);

pub struct Connection {
    handle: Handle<Pinning>,
    /// The host key that matched the pin.
    host_key: Option<russh::keys::PublicKey>,
}

/// The hash for signing with an RSA user key: the best the server lists
/// (RFC 8308), and SHA-256 when it lists nothing. Never SHA-1 (`ssh-rsa`);
/// the hash is ignored for other key types.
pub(super) fn user_rsa_hash(listed: Option<Option<HashAlg>>) -> HashAlg {
    match listed {
        Some(Some(HashAlg::Sha512)) => HashAlg::Sha512,
        _ => HashAlg::Sha256,
    }
}

fn host_port(server: &Server) -> (String, u16) {
    let host = server
        .host
        .strip_prefix('[')
        .and_then(|h| h.strip_suffix(']'))
        .unwrap_or(&server.host);
    (host.to_owned(), server.port)
}

impl Connection {
    pub async fn open(server: &Server, key: KeySigner) -> Result<Self, SshError> {
        Self::open_with_forwards(server, key, None).await
    }

    /// Like `open`; connections the server opens for remote forwards go to `forwarded`.
    pub async fn open_with_forwards(
        server: &Server,
        mut key: KeySigner,
        forwarded: Option<RemoteForwards>,
    ) -> Result<Self, SshError> {
        let seen = Arc::new(Mutex::new(None));
        let accepted = Arc::new(Mutex::new(None));
        let handler = Pinning {
            trusted: server.host_key.clone(),
            seen: seen.clone(),
            accepted: accepted.clone(),
            forwarded,
        };
        let config = Arc::new(client::Config {
            preferred: Preferred {
                key: host_key_algorithms(server.host_key.as_deref()).into(),
                ..Preferred::default()
            },
            inactivity_timeout: Some(Duration::from_secs(120)),
            keepalive_interval: Some(Duration::from_secs(30)),
            ..Default::default()
        });
        let target = host_port(server);
        let connected =
            tokio::time::timeout(CONNECT_TIMEOUT, client::connect(config, target, handler)).await;
        let mut handle = match connected {
            Err(_) => return Err(SshError::Timeout(CONNECT_TIMEOUT.as_secs())),
            Ok(Ok(handle)) => handle,
            Ok(Err(error)) => {
                let seen = seen.lock().unwrap_or_else(|p| p.into_inner()).clone();
                return Err(match (seen, error) {
                    (Some(actual), _) => match check_host(server.host_key.as_deref(), &actual) {
                        HostCheck::Unknown => SshError::HostUnknown {
                            fingerprint: actual,
                        },
                        HostCheck::Changed => SshError::HostChanged {
                            expected: server.host_key.clone().unwrap_or_default(),
                            actual,
                        },
                        HostCheck::Trusted => SshError::Handshake,
                    },
                    (None, russh::Error::IO(io)) => {
                        SshError::Unreachable(server.host.clone(), io.to_string())
                    }
                    (None, other) => SshError::Protocol(other.to_string()),
                });
            }
        };
        let listed = handle
            .best_supported_rsa_hash()
            .await
            .map_err(|e| SshError::Protocol(e.to_string()))?;
        let hash = Some(user_rsa_hash(listed));
        // The key stays in `vantly-secrets`: russh asks the signer for a signature.
        let public = key.public_key().clone();
        let auth = handle
            .authenticate_publickey_with(server.user.clone(), public, hash, &mut key)
            .await
            .map_err(|e| SshError::Protocol(e.to_string()))?;
        if !auth.success() {
            return Err(SshError::AuthRejected);
        }
        let host_key = accepted.lock().unwrap_or_else(|p| p.into_inner()).take();
        Ok(Self { handle, host_key })
    }

    /// Runs one command and collects its output (capped at 1 MiB).
    pub async fn run(&self, command: &str) -> Result<Output, SshError> {
        self.run_within(command, COMMAND_TIMEOUT).await
    }

    /// Like `run` with its own time limit. On timeout or error the channel is
    /// closed explicitly: a dropped `Channel` stays open in russh 0.65, so the
    /// command would keep running and every retry would hold one more of the
    /// server's session slots (sshd `MaxSessions`, 10 by default).
    pub async fn run_within(&self, command: &str, limit: Duration) -> Result<Output, SshError> {
        let timed_out = || SshError::Timeout(limit.as_secs());
        let deadline = tokio::time::Instant::now() + limit;
        let mut channel = tokio::time::timeout_at(deadline, self.handle.channel_open_session())
            .await
            .map_err(|_| timed_out())?
            .map_err(|e| SshError::Protocol(e.to_string()))?;
        let result = match tokio::time::timeout_at(deadline, collect(&mut channel, command)).await {
            Ok(result) => result,
            Err(_) => Err(timed_out()),
        };
        if result.is_err() {
            let _ = tokio::time::timeout(CLOSE_TIMEOUT, channel.close()).await;
        }
        result
    }

    /// Opens an interactive login shell on a pseudo-terminal of the given size.
    pub async fn shell(&self, cols: u32, rows: u32) -> Result<Channel<client::Msg>, SshError> {
        let channel = self
            .handle
            .channel_open_session()
            .await
            .map_err(|e| SshError::Protocol(e.to_string()))?;
        channel
            .request_pty(true, "xterm-256color", cols, rows, 0, 0, &[])
            .await
            .map_err(|e| SshError::Protocol(e.to_string()))?;
        channel
            .request_shell(true)
            .await
            .map_err(|e| SshError::Protocol(e.to_string()))?;
        Ok(channel)
    }

    /// A channel to `host:port` as seen from the server (`-L` and SOCKS).
    pub async fn direct_tcpip(
        &self,
        host: &str,
        port: u16,
        originator_port: u16,
    ) -> Result<Channel<client::Msg>, SshError> {
        self.handle
            .channel_open_direct_tcpip(
                host,
                u32::from(port),
                "127.0.0.1",
                u32::from(originator_port),
            )
            .await
            .map_err(|e| SshError::Protocol(e.to_string()))
    }

    /// Asks the server to listen on its loopback `port` for us (`-R`).
    pub async fn remote_listen(&self, port: u16) -> Result<(), SshError> {
        self.remote_listen_on("127.0.0.1", port).await
    }

    /// The same on `address`. sshd without `GatewayPorts clientspecified`
    /// ignores the address and listens on loopback anyway; it does not say so.
    pub async fn remote_listen_on(&self, address: &str, port: u16) -> Result<(), SshError> {
        self.handle
            .tcpip_forward(address, u32::from(port))
            .await
            .map(|_| ())
            .map_err(|e| SshError::Protocol(e.to_string()))
    }

    /// Asks the server to stop listening (the port closes; open connections stay).
    pub async fn remote_unlisten(&self, address: &str, port: u16) -> Result<(), SshError> {
        self.handle
            .cancel_tcpip_forward(address, u32::from(port))
            .await
            .map_err(|e| SshError::Protocol(e.to_string()))
    }

    /// The host key as a `known_hosts` key (`ssh-ed25519 AAAA…`): the one
    /// that matched the pin, so a tool that trusts it trusts the same host.
    pub fn host_key(&self) -> Option<String> {
        let line = self.host_key.as_ref()?.to_openssh().ok()?;
        Some(
            line.split_whitespace()
                .take(2)
                .collect::<Vec<_>>()
                .join(" "),
        )
    }

    pub fn is_closed(&self) -> bool {
        self.handle.is_closed()
    }

    pub async fn close(self) {
        let _ = self
            .handle
            .disconnect(russh::Disconnect::ByApplication, "", "en")
            .await;
    }
}
