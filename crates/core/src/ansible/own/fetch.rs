//! Downloading one file, and making sure it is exactly the one meant.

use super::catalog::Piece;
use sha2::{Digest, Sha256};
use std::{
    fs, io,
    io::Read,
    path::Path,
    process::{Command, Stdio},
    time::Duration,
};
use vantly_i18n::{Message, Text};

const CURL: &str = "/usr/bin/curl";
const TICK: Duration = Duration::from_millis(100);
/// Where a company network may need them.
const PROXY: [&str; 6] = [
    "https_proxy",
    "HTTPS_PROXY",
    "all_proxy",
    "ALL_PROXY",
    "no_proxy",
    "NO_PROXY",
];

/// Where files come from; tests substitute a fake.
pub(super) trait Fetch {
    /// Puts the file at `to`, reporting the bytes that have arrived. `false`
    /// from `go_on` gives up.
    fn fetch(
        &self,
        piece: &Piece,
        to: &Path,
        go_on: &mut dyn FnMut(u64) -> bool,
    ) -> Result<(), Message>;
}

/// The system's own `curl`: HTTPS only, redirects included.
pub(super) struct Curl;

impl Fetch for Curl {
    fn fetch(
        &self,
        piece: &Piece,
        to: &Path,
        go_on: &mut dyn FnMut(u64) -> bool,
    ) -> Result<(), Message> {
        let failed = |reason: String| {
            Message::from(Text::InstallDownloadFailed)
                .with("name", piece.name)
                .with("reason", reason)
        };
        let mut command = Command::new(CURL);
        command
            // First, or it is ignored: no `.curlrc`.
            .arg("--disable")
            .args(["--fail", "--silent", "--show-error", "--location"])
            .args(["--proto", "=https", "--proto-redir", "=https", "--tlsv1.2"])
            .args([
                "--connect-timeout",
                "20",
                "--speed-limit",
                "1",
                "--speed-time",
                "60",
            ])
            .args(["--max-filesize", &piece.size.to_string()])
            .arg("--output")
            .arg(to)
            .args(["--url", piece.url])
            .env_clear()
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::piped());
        for name in PROXY {
            if let Some(value) = std::env::var_os(name) {
                command.env(name, value);
            }
        }
        let mut child = command.spawn().map_err(|e| failed(e.to_string()))?;
        let status = loop {
            let arrived = fs::metadata(to).map(|m| m.len()).unwrap_or(0);
            // Larger than it may be: whatever it is, it is not our file.
            if !go_on(arrived.min(piece.size)) || arrived > piece.size {
                let _ = child.kill();
                let _ = child.wait();
                return Err(if arrived > piece.size {
                    bad_sum(piece)
                } else {
                    Text::InstallCancelled.into()
                });
            }
            match child.try_wait() {
                Ok(Some(status)) => break status,
                Ok(None) => std::thread::sleep(TICK),
                Err(error) => {
                    let _ = child.kill();
                    let _ = child.wait();
                    return Err(failed(error.to_string()));
                }
            }
        };
        if status.success() {
            return Ok(());
        }
        let mut reason = String::new();
        if let Some(stderr) = child.stderr.take() {
            let _ = stderr.take(2000).read_to_string(&mut reason);
        }
        Err(failed(reason.trim().to_owned()))
    }
}

fn bad_sum(piece: &Piece) -> Message {
    Message::from(Text::InstallBadSum).with("name", piece.name)
}

/// The file is byte for byte the one named in the catalog.
pub(super) fn verify(piece: &Piece, file: &Path) -> Result<(), Message> {
    let sum = sha256(file).map_err(|_| bad_sum(piece))?;
    if sum == piece.sha256 {
        Ok(())
    } else {
        Err(bad_sum(piece))
    }
}

pub(super) fn sha256(file: &Path) -> io::Result<String> {
    let mut file = fs::File::open(file)?;
    let mut hash = Sha256::new();
    io::copy(&mut file, &mut hash)?;
    Ok(hash.finalize().iter().map(|b| format!("{b:02x}")).collect())
}
