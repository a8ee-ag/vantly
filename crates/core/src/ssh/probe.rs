//! The "Check" button: sign in, read a couple of facts, sign out.

use super::{Connection, SshError};
use crate::servers::Server;
use vantly_secrets::KeySigner;

/// A runtime for one thread's SSH work, off the UI thread. One that can't
/// start (no file descriptors left, say) is an error, not a panic: callers
/// tell the user and the app stays up.
pub fn runtime() -> Result<tokio::runtime::Runtime, SshError> {
    tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .map_err(|error| SshError::Protocol(error.to_string()))
}

/// Runs async SSH work on its own runtime (see `runtime`).
pub fn try_block_on<T>(work: impl std::future::Future<Output = T>) -> Result<T, SshError> {
    Ok(runtime()?.block_on(work))
}

/// For tests only: panics if the runtime can't start. App code uses
/// `try_block_on` or `runtime`.
pub fn block_on<T>(work: impl std::future::Future<Output = T>) -> T {
    try_block_on(work).expect("could not start the SSH runtime")
}

/// What the connection check shows: read-only facts about the server.
pub struct Probe {
    pub system: String,
    pub uptime: String,
}

pub async fn probe(server: &Server, key: KeySigner) -> Result<Probe, SshError> {
    let connection = Connection::open(server, key).await?;
    let system = connection.run("uname -srm").await;
    let uptime = connection.run("uptime").await;
    connection.close().await;
    Ok(Probe {
        system: system?.text(),
        uptime: uptime?.text(),
    })
}
