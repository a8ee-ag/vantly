//! A private ssh-agent for one job, such as an Ansible run: tools that speak
//! the agent protocol (`ssh`, `ssh-add`, `ssh-keygen -Y`) can sign with
//! Vantly's keys while the key itself stays here, sealed, opened only for
//! each signature.
//!
//! It answers two requests: list the keys, and sign. Everything else
//! (adding or removing keys, locking, extensions) is refused. The socket
//! lives in a fresh directory only the user can enter (`0700`), is itself
//! `0600`, and is removed with the `Agent`; after that no request is signed
//! even on a connection that is still open.

use crate::signer::KeySigner;
use russh::keys::{HashAlg, ssh_encoding::Encode, ssh_key::public::KeyData};
use std::{
    io::{Read, Write},
    os::unix::{
        fs::{DirBuilderExt, PermissionsExt},
        net::{UnixListener, UnixStream},
    },
    path::{Path, PathBuf},
    sync::{
        Arc,
        atomic::{AtomicBool, AtomicUsize, Ordering},
    },
};
use thiserror::Error;

/// Longer requests are not the agent protocol; a client sending one is dropped.
const MAX_MESSAGE: usize = 256 * 1024;
const FAILURE: u8 = 5;
const REQUEST_IDENTITIES: u8 = 11;
const IDENTITIES_ANSWER: u8 = 12;
const SIGN_REQUEST: u8 = 13;
const SIGN_RESPONSE: u8 = 14;
const RSA_SHA2_256: u32 = 2;
const RSA_SHA2_512: u32 = 4;
/// The comment every key is listed with: ids and names stay in Vantly.
const COMMENT: &[u8] = b"vantly";

#[derive(Debug, Error, PartialEq, Eq)]
pub enum AgentError {
    #[error("could not start the agent: {0}")]
    Start(String),
}

fn start_error(error: impl std::fmt::Display) -> AgentError {
    AgentError::Start(error.to_string())
}

/// A key as the protocol names it (its public blob) with what signs for it.
pub(crate) struct Keys(Vec<(Vec<u8>, KeySigner)>);

impl Keys {
    pub(crate) fn new(signers: Vec<KeySigner>) -> Self {
        let mut keys: Vec<(Vec<u8>, KeySigner)> = Vec::new();
        for signer in signers {
            let Ok(blob) = signer.public_key().key_data().encode_vec() else {
                continue;
            };
            if !keys.iter().any(|(known, _)| *known == blob) {
                keys.push((blob, signer));
            }
        }
        Self(keys)
    }
}

pub struct Agent {
    dir: PathBuf,
    socket: PathBuf,
    stopped: Arc<AtomicBool>,
    signatures: Arc<AtomicUsize>,
}

impl Agent {
    pub fn start(signers: Vec<KeySigner>) -> Result<Self, AgentError> {
        let dir = private_dir()?;
        let socket = dir.join("agent.sock");
        let listener = match UnixListener::bind(&socket) {
            Ok(listener) => listener,
            Err(error) => {
                let _ = std::fs::remove_dir(&dir);
                return Err(start_error(error));
            }
        };
        let agent = Self {
            dir,
            socket,
            stopped: Arc::default(),
            signatures: Arc::default(),
        };
        std::fs::set_permissions(&agent.socket, std::fs::Permissions::from_mode(0o600))
            .map_err(start_error)?;
        let keys = Arc::new(Keys::new(signers));
        let (stopped, signatures) = (agent.stopped.clone(), agent.signatures.clone());
        std::thread::Builder::new()
            .name("vantly-agent".into())
            .spawn(move || {
                for stream in listener.incoming() {
                    if stopped.load(Ordering::SeqCst) {
                        break;
                    }
                    let Ok(stream) = stream else {
                        continue;
                    };
                    let (keys, stopped, signatures) =
                        (keys.clone(), stopped.clone(), signatures.clone());
                    let _ = std::thread::Builder::new()
                        .name("vantly-agent-client".into())
                        .spawn(move || serve(stream, &keys, &stopped, &signatures));
                }
            })
            .map_err(start_error)?;
        Ok(agent)
    }

    /// For `SSH_AUTH_SOCK`.
    pub fn socket(&self) -> &Path {
        &self.socket
    }

    /// Signatures made so far.
    pub fn signatures(&self) -> usize {
        self.signatures.load(Ordering::SeqCst)
    }
}

impl Drop for Agent {
    fn drop(&mut self) {
        self.stopped.store(true, Ordering::SeqCst);
        // Wakes the accept loop so it sees the stop and ends.
        let _ = UnixStream::connect(&self.socket);
        let _ = std::fs::remove_file(&self.socket);
        let _ = std::fs::remove_dir(&self.dir);
    }
}

/// A new directory only the user can enter, in the user's temp folder (on
/// macOS already per user). The socket path stays well under the 104 bytes
/// a Unix socket allows.
fn private_dir() -> Result<PathBuf, AgentError> {
    let mut random = [0u8; 8];
    getrandom::fill(&mut random).map_err(start_error)?;
    let name: String = random.iter().map(|b| format!("{b:02x}")).collect();
    let dir = std::env::temp_dir().join(format!("vantly-{name}"));
    std::fs::DirBuilder::new()
        .mode(0o700)
        .create(&dir)
        .map_err(start_error)?;
    Ok(dir)
}

fn serve(mut stream: UnixStream, keys: &Keys, stopped: &AtomicBool, signatures: &AtomicUsize) {
    while let Some(message) = read_message(&mut stream) {
        let reply = if stopped.load(Ordering::SeqCst) {
            vec![FAILURE]
        } else {
            answer(&message, keys, signatures)
        };
        if write_message(&mut stream, &reply).is_err() {
            return;
        }
    }
}

fn read_message(stream: &mut UnixStream) -> Option<Vec<u8>> {
    let mut length = [0u8; 4];
    stream.read_exact(&mut length).ok()?;
    let length = u32::from_be_bytes(length) as usize;
    if length == 0 || length > MAX_MESSAGE {
        return None;
    }
    let mut message = vec![0u8; length];
    stream.read_exact(&mut message).ok()?;
    Some(message)
}

fn write_message(stream: &mut UnixStream, message: &[u8]) -> std::io::Result<()> {
    stream.write_all(&(message.len() as u32).to_be_bytes())?;
    stream.write_all(message)
}

fn put_string(out: &mut Vec<u8>, bytes: &[u8]) {
    out.extend((bytes.len() as u32).to_be_bytes());
    out.extend_from_slice(bytes);
}

fn take_u32(rest: &mut &[u8]) -> Option<u32> {
    let (head, tail) = rest.split_first_chunk::<4>()?;
    *rest = tail;
    Some(u32::from_be_bytes(*head))
}

fn take_string<'a>(rest: &mut &'a [u8]) -> Option<&'a [u8]> {
    let length = take_u32(rest)? as usize;
    let (string, tail) = rest.split_at_checked(length)?;
    *rest = tail;
    Some(string)
}

/// The reply to one request (without its length).
pub(crate) fn answer(message: &[u8], keys: &Keys, signatures: &AtomicUsize) -> Vec<u8> {
    match message.split_first() {
        Some((&REQUEST_IDENTITIES, [])) => {
            let mut reply = vec![IDENTITIES_ANSWER];
            reply.extend((keys.0.len() as u32).to_be_bytes());
            for (blob, _) in &keys.0 {
                put_string(&mut reply, blob);
                put_string(&mut reply, COMMENT);
            }
            reply
        }
        Some((&SIGN_REQUEST, request)) => match sign(request, keys) {
            Some(signature) => {
                signatures.fetch_add(1, Ordering::SeqCst);
                let mut reply = vec![SIGN_RESPONSE];
                put_string(&mut reply, &signature);
                reply
            }
            None => vec![FAILURE],
        },
        _ => vec![FAILURE],
    }
}

/// `string key, string data, uint32 flags`. RSA signs with SHA-2 only when
/// the client asks for it; without the flag it would be SHA-1, refused.
fn sign(mut request: &[u8], keys: &Keys) -> Option<Vec<u8>> {
    let blob = take_string(&mut request)?;
    let data = take_string(&mut request)?;
    let flags = take_u32(&mut request)?;
    if !request.is_empty() {
        return None;
    }
    let (_, signer) = keys.0.iter().find(|(known, _)| known == blob)?;
    let hash = match signer.public_key().key_data() {
        KeyData::Rsa(_) if flags & RSA_SHA2_512 != 0 => Some(HashAlg::Sha512),
        KeyData::Rsa(_) if flags & RSA_SHA2_256 != 0 => Some(HashAlg::Sha256),
        _ => None,
    };
    signer.signature(hash, data).ok()
}
