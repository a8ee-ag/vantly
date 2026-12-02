//! Parsing, generating and describing SSH private keys. Pure logic, no storage.

use russh::keys::{
    Algorithm, HashAlg, PrivateKey, decode_secret_key,
    ssh_key::{self, Kdf, LineEnding, private::Ed25519Keypair},
};
use thiserror::Error;
use zeroize::Zeroizing;

#[derive(Debug, Error, PartialEq, Eq)]
pub enum KeyError {
    #[error("the key needs a passphrase")]
    NeedsPassphrase,
    #[error("wrong passphrase")]
    WrongPassphrase,
    #[error("not a private SSH key")]
    Invalid,
    #[error("a public key was given")]
    PublicKeyGiven,
    #[error("unsupported key type {0}")]
    Unsupported(String),
    /// More text than any SSH key needs.
    #[error("the key text is too large")]
    TooLarge,
    /// The passphrase KDF asks for so much work that checking it would hang.
    #[error("the key's passphrase KDF is too costly")]
    CostlyKdf,
}

impl From<KeyLimit> for KeyError {
    fn from(limit: KeyLimit) -> Self {
        match limit {
            KeyLimit::TooLarge => KeyError::TooLarge,
            KeyLimit::CostlyKdf => KeyError::CostlyKdf,
        }
    }
}

/// What the library shows about a key; never contains secret material.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct KeyInfo {
    pub algorithm: String,
    pub fingerprint: String,
    pub public_openssh: String,
    pub comment: String,
}

/// A decrypted private key on its way into the keychain. Outside this crate
/// only its public facts are readable; it is consumed by `Keyring::store`.
pub struct Material {
    info: KeyInfo,
    /// Unencrypted OpenSSH PEM; wiped on drop.
    openssh: Zeroizing<String>,
}

impl Material {
    pub fn info(&self) -> &KeyInfo {
        &self.info
    }

    pub(crate) fn openssh(&self) -> &str {
        &self.openssh
    }
}

pub(crate) fn describe(key: &PrivateKey) -> KeyInfo {
    let public = key.public_key();
    KeyInfo {
        algorithm: key.algorithm().as_str().to_owned(),
        fingerprint: key.fingerprint(HashAlg::Sha256).to_string(),
        // Encoding a public key cannot fail for keys we accepted.
        public_openssh: public.to_openssh().unwrap_or_default(),
        comment: key.comment().to_string(),
    }
}

fn material(key: &PrivateKey) -> Result<Material, KeyError> {
    match key.algorithm() {
        Algorithm::Ed25519 | Algorithm::Rsa { .. } | Algorithm::Ecdsa { .. } => {}
        other => return Err(KeyError::Unsupported(other.as_str().to_owned())),
    }
    let openssh = key
        .to_openssh(LineEnding::LF)
        .map_err(|_| KeyError::Invalid)?;
    Ok(Material {
        info: describe(key),
        openssh,
    })
}

/// Key files are a few kilobytes; anything larger is not a key.
pub const MAX_KEY_TEXT: usize = 64 * 1024;
/// bcrypt rounds of an OpenSSH key; ssh-keygen uses 16 (24 lately), `-a 100`
/// is common. The rounds come from the key file itself: without a bound a
/// planted key would keep the CPU busy for hours.
pub const MAX_KDF_ROUNDS: u32 = 1024;
/// Argon2 limits for PuTTY keys, the same idea: memory in KiB, passes, lanes.
const MAX_ARGON2_MEMORY: u64 = 1024 * 1024;
const MAX_ARGON2_PASSES: u64 = 64;
const MAX_ARGON2_LANES: u64 = 16;

const OPENSSH_BEGIN: &str = "-----BEGIN OPENSSH PRIVATE KEY-----";
const OPENSSH_END: &str = "-----END OPENSSH PRIVATE KEY-----";

/// A key refused before any parsing or decryption work is spent on it.
#[derive(Debug, Error, PartialEq, Eq)]
pub enum KeyLimit {
    #[error("the key text is too large")]
    TooLarge,
    #[error("the key's passphrase protection is too costly to check")]
    CostlyKdf,
}

/// Cheap checks of untrusted key text; `parse_key` runs them too. Exposed so
/// the interface can name the reason (`KeyError` has no variants for it yet).
pub fn check_key_limits(text: &str) -> Result<(), KeyLimit> {
    if text.len() > MAX_KEY_TEXT {
        return Err(KeyLimit::TooLarge);
    }
    if let Some(Ok(key)) = openssh_block(text).map(PrivateKey::from_openssh)
        && let Kdf::Bcrypt { rounds, .. } = key.kdf()
        && *rounds > MAX_KDF_ROUNDS
    {
        return Err(KeyLimit::CostlyKdf);
    }
    if is_ppk(text) && !argon2_within_limits(text) {
        return Err(KeyLimit::CostlyKdf);
    }
    Ok(())
}

/// The OpenSSH PEM block of `text`, lines trimmed (pasted text may carry
/// `\r` or indentation); `Some("")` when it starts but never ends.
fn openssh_block(text: &str) -> Option<String> {
    let mut lines = text.lines().map(str::trim);
    lines.find(|line| *line == OPENSSH_BEGIN)?;
    let mut block = vec![OPENSSH_BEGIN];
    for line in lines {
        block.push(line);
        if line == OPENSSH_END {
            return Some(block.join("\n"));
        }
    }
    Some(String::new())
}

fn is_ppk(text: &str) -> bool {
    text.trim_start().starts_with("PuTTY-User-Key-File-")
}

/// PuTTY header field `name: value`.
fn ppk_field<'a>(text: &'a str, name: &str) -> Option<&'a str> {
    text.lines()
        .find_map(|line| line.strip_prefix(name)?.strip_prefix(':'))
        .map(str::trim)
}

fn argon2_within_limits(text: &str) -> bool {
    let within = |name, max| match ppk_field(text, name) {
        None => true,
        Some(value) => value.parse::<u64>().is_ok_and(|value| value <= max),
    };
    within("Argon2-Memory", MAX_ARGON2_MEMORY)
        && within("Argon2-Passes", MAX_ARGON2_PASSES)
        && within("Argon2-Parallelism", MAX_ARGON2_LANES)
}

/// Whether the text says it is passphrase-protected, for formats where the
/// decoder can't tell a wrong passphrase from a damaged key.
fn looks_encrypted(text: &str) -> bool {
    text.contains("-----BEGIN ENCRYPTED PRIVATE KEY-----")
        || text.contains("Proc-Type: 4,ENCRYPTED")
        || (is_ppk(text) && ppk_field(text, "Encryption").is_some_and(|value| value != "none"))
}

/// OpenSSH keys are decoded here, not by russh: the KDF is checked before
/// decryption, and only a failed decryption means a wrong passphrase.
fn decode_openssh(block: &str, passphrase: Option<&str>) -> Result<PrivateKey, KeyError> {
    let key = PrivateKey::from_openssh(block).map_err(|_| KeyError::Invalid)?;
    if !key.is_encrypted() {
        return Ok(key);
    }
    let passphrase = passphrase.ok_or(KeyError::NeedsPassphrase)?;
    key.decrypt(passphrase).map_err(|error| match error {
        // A checksum or tag mismatch after decryption: the passphrase is wrong.
        ssh_key::Error::Crypto => KeyError::WrongPassphrase,
        _ => KeyError::Invalid,
    })
}

/// PEM (PKCS#1, PKCS#5, PKCS#8) and PuTTY keys through russh.
fn decode_other(text: &str, passphrase: Option<&str>) -> Result<PrivateKey, KeyError> {
    let Some(given) = passphrase else {
        return match decode_secret_key(text, None) {
            Ok(key) => Ok(key),
            Err(russh::keys::Error::KeyIsEncrypted) => Err(KeyError::NeedsPassphrase),
            Err(_) if looks_encrypted(text) => Err(KeyError::NeedsPassphrase),
            Err(_) => Err(KeyError::Invalid),
        };
    };
    match decode_secret_key(text, Some(given)) {
        Ok(key) => Ok(key),
        // A key that was never encrypted fails with any passphrase in some
        // formats: it opens without one, so the passphrase was just not needed.
        Err(_) => match decode_secret_key(text, None) {
            Ok(key) => Ok(key),
            Err(_) if looks_encrypted(text) => Err(KeyError::WrongPassphrase),
            Err(_) => Err(KeyError::Invalid),
        },
    }
}

/// Accepts a key file's contents or pasted text; the passphrase is used once and dropped.
pub fn parse_key(text: &str, passphrase: Option<&str>) -> Result<Material, KeyError> {
    let text = text.trim();
    if text.starts_with("ssh-") || text.starts_with("ecdsa-") {
        return Err(KeyError::PublicKeyGiven);
    }
    // Until `KeyError` can say why, an oversized or costly key is just not accepted.
    check_key_limits(text)?;
    let passphrase = passphrase.filter(|p| !p.is_empty());
    let key = match openssh_block(text) {
        Some(block) => decode_openssh(&block, passphrase)?,
        None => decode_other(text, passphrase)?,
    };
    if key.is_encrypted() {
        return Err(KeyError::NeedsPassphrase);
    }
    material(&key)
}

/// A fresh ed25519 key; its private half exists only in memory and the keychain.
pub fn generate_key(comment: &str) -> Material {
    let mut seed = Zeroizing::new([0u8; 32]);
    getrandom::fill(seed.as_mut()).expect("system random generator is unavailable");
    let mut key = PrivateKey::from(Ed25519Keypair::from_seed(&seed));
    key.set_comment(comment);
    material(&key).expect("a freshly generated ed25519 key always encodes")
}

/// Turns stored material back into a key for signing.
pub(crate) fn restore(openssh: &str) -> Result<PrivateKey, KeyError> {
    PrivateKey::from_openssh(openssh).map_err(|_| KeyError::Invalid)
}
