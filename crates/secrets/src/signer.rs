//! Signing for SSH sign-in, like ssh-agent: the caller hands over the bytes
//! the server wants signed and gets back the signature, never the key.

use crate::{keyring, session_key::SessionKey, store::SecretError};
use russh::{
    SendError,
    keys::{
        HashAlg, PublicKey,
        agent::AgentIdentity,
        signature::Signer as _,
        ssh_encoding::Encode,
        ssh_key::{Signature, private::KeypairData, public::KeyData},
    },
};
use std::sync::Arc;
use thiserror::Error;

#[derive(Debug, Error)]
pub enum SignError {
    #[error(transparent)]
    Secret(#[from] SecretError),
    #[error("the server asked to sign with a different key")]
    WrongKey,
    #[error("could not sign: {0}")]
    Sign(String),
    #[error("the SSH session closed while signing")]
    Closed,
    #[error("refusing to sign with RSA over SHA-1")]
    Sha1Refused,
}

impl From<SendError> for SignError {
    fn from(_: SendError) -> Self {
        SignError::Closed
    }
}

/// One key, ready to sign while the session is open. Holds the sealed key
/// and opens it for each signature only; clones are cheap.
#[derive(Clone)]
pub struct KeySigner {
    session: SessionKey,
    id: String,
    sealed: Arc<[u8]>,
    public: PublicKey,
}

impl KeySigner {
    pub(crate) fn new(session: SessionKey, id: String, sealed: Vec<u8>, public: PublicKey) -> Self {
        Self {
            session,
            id,
            sealed: sealed.into(),
            public,
        }
    }

    pub fn public_key(&self) -> &PublicKey {
        &self.public
    }

    /// The SSH wire encoding of a signature over `data`. For RSA, `hash_alg`
    /// picks rsa-sha2-256/512; `None` would be legacy SHA-1 (`ssh-rsa`),
    /// which is refused: SHA-1 signatures can be forged for chosen prefixes.
    pub(crate) fn signature(
        &self,
        hash_alg: Option<HashAlg>,
        data: &[u8],
    ) -> Result<Vec<u8>, SignError> {
        if hash_alg.is_none() && matches!(self.public.key_data(), KeyData::Rsa(_)) {
            return Err(SignError::Sha1Refused);
        }
        let private = keyring::open(&self.session, &self.id, &self.sealed)?;
        let signature: Signature = match private.key_data() {
            KeypairData::Rsa(rsa) => (rsa, hash_alg).try_sign(data),
            keypair => keypair.try_sign(data),
        }
        .map_err(|error| SignError::Sign(error.to_string()))?;
        signature
            .encode_vec()
            .map_err(|error| SignError::Sign(error.to_string()))
    }

    /// Appends the signature to `to_sign`, which is what russh sends on.
    pub(crate) fn sign_request(
        &self,
        identity: &AgentIdentity,
        hash_alg: Option<HashAlg>,
        mut to_sign: Vec<u8>,
    ) -> Result<Vec<u8>, SignError> {
        let asked = match identity {
            AgentIdentity::PublicKey { key, .. } => key,
            AgentIdentity::Certificate { .. } => return Err(SignError::WrongKey),
        };
        if asked.key_data() != self.public.key_data() {
            return Err(SignError::WrongKey);
        }
        let signature = self.signature(hash_alg, &to_sign)?;
        signature
            .encode(&mut to_sign)
            .map_err(|error| SignError::Sign(error.to_string()))?;
        Ok(to_sign)
    }
}

impl russh::Signer for KeySigner {
    type Error = SignError;

    #[allow(clippy::manual_async_fn)]
    fn auth_sign(
        &mut self,
        key: &AgentIdentity,
        hash_alg: Option<HashAlg>,
        to_sign: Vec<u8>,
    ) -> impl Future<Output = Result<Vec<u8>, Self::Error>> + Send {
        // Signing is quick and local: done before the future, so it borrows nothing.
        let result = self.sign_request(key, hash_alg, to_sign);
        async move { result }
    }
}
