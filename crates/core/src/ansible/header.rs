//! What a playbook asks for before it runs, declared in its opening
//! comments:
//!
//! ```yaml
//! # vantly: secret root_password Root password on the new machine
//! ```
//!
//! Each secret is asked for at run time, passed in a private vars file and
//! masked in everything shown; it is never saved.

/// The opening comments are read up to the first line that is not one.
const MARK: &str = "vantly:";
const MAX_VAR: usize = 64;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SecretAsk {
    /// The Ansible variable it fills.
    pub name: String,
    /// What to ask; may be empty.
    pub label: String,
}

/// A variable name Ansible accepts: `[a-z_][a-z0-9_]*`.
pub fn valid_var(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= MAX_VAR
        && name
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_')
        && !name.starts_with(|c: char| c.is_ascii_digit())
}

/// The secrets a playbook declares, in order, each once.
pub fn secret_asks(text: &str) -> Vec<SecretAsk> {
    let mut asks: Vec<SecretAsk> = Vec::new();
    for line in text.lines() {
        let line = line.trim();
        if line.is_empty() || line == "---" {
            continue;
        }
        let Some(comment) = line.strip_prefix('#') else {
            break;
        };
        let Some(rest) = comment.trim_start().strip_prefix(MARK) else {
            continue;
        };
        let mut words = rest.split_whitespace();
        if words.next() != Some("secret") {
            continue;
        }
        let Some(name) = words.next().filter(|n| valid_var(n)) else {
            continue;
        };
        if asks.iter().any(|ask| ask.name == name) {
            continue;
        }
        asks.push(SecretAsk {
            name: name.to_owned(),
            label: words.collect::<Vec<_>>().join(" "),
        });
    }
    asks
}

/// What is shown in place of a secret.
pub const MASK: &str = "********";

/// `text` with every secret value replaced by `MASK`, longest first so a
/// secret that contains another is not half shown.
pub fn mask(text: &str, secrets: &[&str]) -> String {
    let mut values: Vec<&str> = secrets.iter().copied().filter(|s| !s.is_empty()).collect();
    values.sort_by_key(|s| std::cmp::Reverse(s.len()));
    let mut out = text.to_owned();
    for value in values {
        if out.contains(value) {
            out = out.replace(value, MASK);
        }
    }
    out
}
