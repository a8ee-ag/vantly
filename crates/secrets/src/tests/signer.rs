//! The signer answers like ssh-agent: the bytes it was asked to sign, followed
//! by an SSH signature that the key's public half verifies.

use crate::{Keyring, MemorySecrets, SecretError, SessionKey, SignError, generate_key, parse_key};
use russh::keys::{
    HashAlg, PublicKey,
    agent::AgentIdentity,
    signature::Verifier,
    ssh_encoding::{Decode, Reader},
    ssh_key::Signature,
};

const RSA: &str = include_str!("fixtures/rsa");

fn identity(key: &PublicKey) -> AgentIdentity {
    AgentIdentity::PublicKey {
        key: key.clone(),
        comment: String::new(),
    }
}

/// Splits russh's buffer back into the signed data and the signature.
fn split(signed: &[u8], data_len: usize) -> (&[u8], Signature) {
    let (data, mut rest) = signed.split_at(data_len);
    let blob = Vec::<u8>::decode(&mut rest).unwrap();
    assert!(rest.is_finished());
    (data, Signature::decode(&mut blob.as_slice()).unwrap())
}

#[test]
fn ed25519_signature_verifies_and_is_appended() {
    let secrets = MemorySecrets::default();
    let session = SessionKey::generate();
    let keyring = Keyring::new(&secrets);
    let material = generate_key("test");
    let fingerprint = material.info().fingerprint.clone();
    keyring.store(&session, "k", material).unwrap();

    let signer = keyring.signer(&session, "k").unwrap();
    assert_eq!(
        signer.public_key().fingerprint(HashAlg::Sha256).to_string(),
        fingerprint
    );
    let data = b"session id and userauth request".to_vec();
    let signed = signer
        .sign_request(&identity(signer.public_key()), None, data.clone())
        .unwrap();
    let (prefix, signature) = split(&signed, data.len());
    assert_eq!(prefix, data.as_slice());
    Verifier::verify(signer.public_key().key_data(), &data, &signature).unwrap();
}

#[test]
fn rsa_uses_the_negotiated_hash() {
    let secrets = MemorySecrets::default();
    let session = SessionKey::generate();
    let keyring = Keyring::new(&secrets);
    keyring
        .store(&session, "rsa", parse_key(RSA, None).unwrap())
        .unwrap();
    let signer = keyring.signer(&session, "rsa").unwrap();

    let data = b"payload".to_vec();
    let signed = signer
        .sign_request(
            &identity(signer.public_key()),
            Some(HashAlg::Sha256),
            data.clone(),
        )
        .unwrap();
    let (_, signature) = split(&signed, data.len());
    assert_eq!(signature.algorithm().as_str(), "rsa-sha2-256");
    Verifier::verify(signer.public_key().key_data(), &data, &signature).unwrap();
}

#[test]
fn refuses_to_sign_for_another_key() {
    let secrets = MemorySecrets::default();
    let session = SessionKey::generate();
    let keyring = Keyring::new(&secrets);
    keyring.store(&session, "k", generate_key("a")).unwrap();
    let signer = keyring.signer(&session, "k").unwrap();

    let other = parse_key(RSA, None).unwrap();
    let other = PublicKey::from_openssh(&other.info().public_openssh).unwrap();
    assert!(matches!(
        signer.sign_request(&identity(&other), None, b"x".to_vec()),
        Err(SignError::WrongKey)
    ));
}

#[test]
fn missing_or_foreign_keys_give_no_signer() {
    let secrets = MemorySecrets::default();
    let session = SessionKey::generate();
    let keyring = Keyring::new(&secrets);
    assert_eq!(
        keyring
            .signer(&session, "none")
            .err()
            .map(|e| e.to_string()),
        Some(SecretError::Missing.to_string())
    );

    keyring.store(&session, "k", generate_key("a")).unwrap();
    // Another session key cannot open it.
    assert!(matches!(
        keyring.signer(&SessionKey::generate(), "k"),
        Err(SecretError::Corrupt)
    ));
    keyring.delete("k").unwrap();
    assert!(matches!(
        keyring.signer(&session, "k"),
        Err(SecretError::Missing)
    ));
}

/// `ssh-rsa` (SHA-1) is never signed, even if asked.
#[test]
fn rsa_refuses_sha1() {
    let secrets = MemorySecrets::default();
    let session = SessionKey::generate();
    let keyring = Keyring::new(&secrets);
    keyring
        .store(&session, "rsa", parse_key(RSA, None).unwrap())
        .unwrap();
    let signer = keyring.signer(&session, "rsa").unwrap();
    assert!(matches!(
        signer.sign_request(&identity(signer.public_key()), None, b"x".to_vec()),
        Err(SignError::Sha1Refused)
    ));
}
