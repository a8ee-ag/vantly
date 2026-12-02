//! Data sealed with the session key (XChaCha20-Poly1305). What the data is
//! (a key id, a file name) is bound in as associated data, so a blob cannot
//! be moved to another place and still open.

use crate::{session_key::SessionKey, store::SecretError};
use chacha20poly1305::{
    XChaCha20Poly1305, XNonce,
    aead::{Aead, KeyInit, Payload},
};
use zeroize::Zeroizing;

const NONCE: usize = 24;
const DOMAIN: &str = "vantly.ssh-key.v1:";

fn cipher(key: &SessionKey) -> XChaCha20Poly1305 {
    XChaCha20Poly1305::new(key.bytes().into())
}

/// The key id is bound in, so a sealed blob cannot be swapped onto another key.
fn aad(id: &str) -> Vec<u8> {
    format!("{DOMAIN}{id}").into_bytes()
}

pub(crate) fn seal(key: &SessionKey, id: &str, plaintext: &[u8]) -> Vec<u8> {
    seal_with(key, &aad(id), plaintext)
}

pub(crate) fn open(
    key: &SessionKey,
    id: &str,
    sealed: &[u8],
) -> Result<Zeroizing<Vec<u8>>, SecretError> {
    open_with(key, &aad(id), sealed)
}

pub(crate) fn seal_with(key: &SessionKey, aad: &[u8], plaintext: &[u8]) -> Vec<u8> {
    let mut nonce = [0u8; NONCE];
    getrandom::fill(&mut nonce).expect("system random generator is unavailable");
    let ciphertext = cipher(key)
        .encrypt(
            XNonce::from_slice(&nonce),
            Payload {
                msg: plaintext,
                aad,
            },
        )
        .expect("XChaCha20-Poly1305 encryption cannot fail for in-memory data");
    [nonce.as_slice(), &ciphertext].concat()
}

pub(crate) fn open_with(
    key: &SessionKey,
    aad: &[u8],
    sealed: &[u8],
) -> Result<Zeroizing<Vec<u8>>, SecretError> {
    if sealed.len() <= NONCE {
        return Err(SecretError::Corrupt);
    }
    let (nonce, ciphertext) = sealed.split_at(NONCE);
    cipher(key)
        .decrypt(
            XNonce::from_slice(nonce),
            Payload {
                msg: ciphertext,
                aad,
            },
        )
        .map(Zeroizing::new)
        .map_err(|_| SecretError::Corrupt)
}
