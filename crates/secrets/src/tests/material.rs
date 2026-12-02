//! Fixtures are throwaway keys generated with ssh-keygen only for these tests;
//! `fixtures/fingerprints.txt` holds the fingerprints ssh-keygen reported.

use crate::material::{
    KeyError, KeyLimit, MAX_KEY_TEXT, check_key_limits, describe, generate_key, parse_key, restore,
};

const ED25519_ENCRYPTED: &str = include_str!("fixtures/ed25519_encrypted");
const ED25519_PUBLIC: &str = include_str!("fixtures/ed25519_encrypted.pub");
const RSA: &str = include_str!("fixtures/rsa");
const ECDSA: &str = include_str!("fixtures/ecdsa");
const RSA_PEM: &str = include_str!("fixtures/rsa_pem");
const RSA_PKCS8: &str = include_str!("fixtures/rsa_pkcs8");
/// `ed25519_encrypted` with its bcrypt rounds rewritten to 4 000 000 000:
/// what a planted key would carry to hang the app.
const ED25519_COSTLY: &str = include_str!("fixtures/ed25519_costly");
const FINGERPRINTS: &str = include_str!("fixtures/fingerprints.txt");

fn expected(name: &str) -> &'static str {
    FINGERPRINTS
        .lines()
        .find_map(|line| line.strip_prefix(&format!("{name} ")))
        .unwrap()
}

#[test]
fn fingerprints_match_ssh_keygen() {
    let cases = [
        ("rsa", parse_key(RSA, None).unwrap()),
        ("ecdsa", parse_key(ECDSA, None).unwrap()),
        ("rsa_pem", parse_key(RSA_PEM, None).unwrap()),
        ("rsa_pkcs8", parse_key(RSA_PKCS8, None).unwrap()),
        (
            "ed25519_encrypted",
            parse_key(ED25519_ENCRYPTED, Some("test-passphrase")).unwrap(),
        ),
    ];
    for (name, imported) in cases {
        assert_eq!(imported.info().fingerprint, expected(name), "{name}");
    }
}

#[test]
fn passphrase_is_required_and_checked() {
    assert_eq!(
        parse_key(ED25519_ENCRYPTED, None).err(),
        Some(KeyError::NeedsPassphrase)
    );
    assert_eq!(
        parse_key(ED25519_ENCRYPTED, Some("wrong")).err(),
        Some(KeyError::WrongPassphrase)
    );
}

#[test]
fn stored_material_is_decrypted_and_restorable() {
    let imported = parse_key(ED25519_ENCRYPTED, Some("test-passphrase")).unwrap();
    assert!(!imported.openssh().contains("aes256-ctr"));
    let restored = restore(imported.openssh()).unwrap();
    assert_eq!(&describe(&restored), imported.info());
}

#[test]
fn public_keys_and_garbage_are_rejected() {
    assert_eq!(
        parse_key(ED25519_PUBLIC, None).err(),
        Some(KeyError::PublicKeyGiven)
    );
    assert_eq!(parse_key("hello", None).err(), Some(KeyError::Invalid));
}

#[test]
fn generated_keys_are_unique_ed25519() {
    let a = generate_key("vantly test");
    let b = generate_key("vantly test");
    assert_eq!(a.info().algorithm, "ssh-ed25519");
    assert!(a.info().public_openssh.starts_with("ssh-ed25519 "));
    assert_ne!(a.info().fingerprint, b.info().fingerprint);
}

#[test]
fn a_costly_kdf_is_refused_before_any_work() {
    assert_eq!(check_key_limits(ED25519_COSTLY), Err(KeyLimit::CostlyKdf));
    let started = std::time::Instant::now();
    assert_eq!(
        parse_key(ED25519_COSTLY, Some("test-passphrase")).err(),
        Some(KeyError::CostlyKdf)
    );
    assert_eq!(
        parse_key(ED25519_COSTLY, None).err(),
        Some(KeyError::CostlyKdf)
    );
    assert!(started.elapsed() < std::time::Duration::from_secs(1));
    // Ordinary keys pass, whatever is pasted around them.
    assert_eq!(check_key_limits(ED25519_ENCRYPTED), Ok(()));
    let pasted = format!("my key:\r\n{}", ED25519_ENCRYPTED.replace('\n', "\r\n"));
    assert_eq!(check_key_limits(&pasted), Ok(()));
    assert!(parse_key(&pasted, Some("test-passphrase")).is_ok());
    let costly_pasted = format!("my key:\n{ED25519_COSTLY}");
    assert_eq!(check_key_limits(&costly_pasted), Err(KeyLimit::CostlyKdf));
}

#[test]
fn oversized_text_is_refused() {
    let huge = format!("{RSA}{}", " ".repeat(MAX_KEY_TEXT));
    assert_eq!(check_key_limits(&huge), Err(KeyLimit::TooLarge));
    assert_eq!(
        parse_key(&format!("{huge}x"), None).err(),
        Some(KeyError::TooLarge)
    );
}

#[test]
fn putty_argon2_parameters_are_bounded() {
    let ppk = |memory: u64| {
        format!(
            "PuTTY-User-Key-File-3: ssh-ed25519\nEncryption: aes256-cbc\nKey-Derivation: Argon2id\nArgon2-Memory: {memory}\nArgon2-Passes: 8\nArgon2-Parallelism: 1\n"
        )
    };
    assert_eq!(check_key_limits(&ppk(8192)), Ok(()));
    assert_eq!(check_key_limits(&ppk(1 << 40)), Err(KeyLimit::CostlyKdf));
}

/// A passphrase is not blamed for a key that is merely damaged or was never encrypted.
#[test]
fn only_a_failed_decryption_is_a_wrong_passphrase() {
    assert_eq!(
        parse_key("hello", Some("pass")).err(),
        Some(KeyError::Invalid)
    );
    let damaged = "-----BEGIN OPENSSH PRIVATE KEY-----\nAAAA\n-----END OPENSSH PRIVATE KEY-----";
    assert_eq!(
        parse_key(damaged, Some("pass")).err(),
        Some(KeyError::Invalid)
    );
    let unterminated = "-----BEGIN OPENSSH PRIVATE KEY-----\nb3BlbnNzaC1rZXktdjEAAAAA";
    assert_eq!(
        parse_key(unterminated, Some("pass")).err(),
        Some(KeyError::Invalid)
    );
    // Unencrypted keys open even when a passphrase was typed by mistake.
    for key in [RSA, RSA_PEM, ECDSA, RSA_PKCS8] {
        assert!(parse_key(key, Some("not needed")).is_ok());
    }
    assert_eq!(
        parse_key(ED25519_ENCRYPTED, Some("wrong")).err(),
        Some(KeyError::WrongPassphrase)
    );
}
