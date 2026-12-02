//! Private keys in the store, sealed with the session key, one account per key.

use crate::{
    material::{self, Material},
    seal,
    session_key::SessionKey,
    signer::KeySigner,
    store::{SecretError, SecretStore},
};

fn account(id: &str) -> String {
    format!("ssh-key:{id}")
}

pub struct Keyring<'a> {
    store: &'a dyn SecretStore,
}

impl<'a> Keyring<'a> {
    pub fn new(store: &'a dyn SecretStore) -> Self {
        Self { store }
    }

    /// Seals the key under `id`; the plaintext is wiped when `material` drops here.
    pub fn store(
        &self,
        session: &SessionKey,
        id: &str,
        material: Material,
    ) -> Result<(), SecretError> {
        let sealed = seal::seal(session, id, material.openssh().as_bytes());
        self.store.put(&account(id), &sealed)
    }

    pub fn delete(&self, id: &str) -> Result<(), SecretError> {
        self.store.delete(&account(id))
    }

    /// A signer for the key. Opens it once to prove it is intact and to take
    /// the public half; the private half is opened again only per signature.
    pub fn signer(&self, session: &SessionKey, id: &str) -> Result<KeySigner, SecretError> {
        let sealed = self.store.get(&account(id))?.ok_or(SecretError::Missing)?;
        let public = {
            let private = open(session, id, &sealed)?;
            private.public_key().clone()
        };
        Ok(KeySigner::new(
            session.clone(),
            id.to_owned(),
            sealed,
            public,
        ))
    }
}

/// Decrypts and parses a sealed key; the caller drops it as soon as possible.
pub(crate) fn open(
    session: &SessionKey,
    id: &str,
    sealed: &[u8],
) -> Result<russh::keys::PrivateKey, SecretError> {
    let openssh = seal::open(session, id, sealed)?;
    let text = std::str::from_utf8(&openssh).map_err(|_| SecretError::Corrupt)?;
    material::restore(text).map_err(|_| SecretError::Corrupt)
}
