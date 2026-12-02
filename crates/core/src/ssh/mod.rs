//! SSH sessions: key-only sign-in and host key pinning.
//!
//! The host key is checked inside the handshake, before our key is offered:
//! an unknown or changed host never sees a signature from us.

mod connection;
mod error;
mod host;
mod output;
mod probe;

pub use connection::Connection;
pub use error::SshError;
pub use host::{Forwarded, HostCheck, RemoteForwards, check_host, fingerprint, host_pin};
pub use output::Output;
pub use probe::{Probe, block_on, probe, runtime, try_block_on};

#[cfg(test)]
#[path = "tests/ssh.rs"]
mod tests;
