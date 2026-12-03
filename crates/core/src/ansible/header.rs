//! What a playbook asks for before it runs, declared in its opening
//! comments:
//!
//! ```yaml
//! # vantly: secret root_password Root password on the new machine
//! ```
//!
//! Each secret is asked for at run time, passed in a private vars file and
//! masked in everything shown; it is never saved.

use serde_json::Value;
use zeroize::Zeroizing;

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

/// Hides secret values in what is shown: as typed, and as they look inside
/// JSON, a Python string or a quoted shell word.
pub(super) struct Masker(Vec<Zeroizing<String>>);

impl Masker {
    pub(super) fn new(secrets: &[&str]) -> Self {
        let mut forms: Vec<Zeroizing<String>> = Vec::new();
        for secret in secrets.iter().copied().filter(|s| !s.is_empty()) {
            for form in written(secret) {
                if !forms.contains(&form) {
                    forms.push(form);
                }
            }
        }
        // Longest first: a secret that contains another is not half shown.
        forms.sort_by_key(|form| std::cmp::Reverse(form.len()));
        Self(forms)
    }

    pub(super) fn text(&self, text: &str) -> String {
        let mut out = text.to_owned();
        for form in &self.0 {
            if out.contains(form.as_str()) {
                out = out.replace(form.as_str(), MASK);
            }
        }
        out
    }

    /// The same in every string, key and number of a JSON value. Done before
    /// it is written out, so escaping cannot hide a secret from us.
    pub(super) fn value(&self, value: &Value) -> Value {
        match value {
            Value::String(text) => Value::String(self.text(text)),
            Value::Number(number) => {
                let shown = number.to_string();
                let hidden = self.text(&shown);
                if hidden == shown {
                    value.clone()
                } else {
                    Value::String(hidden)
                }
            }
            Value::Array(list) => Value::Array(list.iter().map(|v| self.value(v)).collect()),
            Value::Object(map) => Value::Object(
                map.iter()
                    .map(|(key, v)| (self.text(key), self.value(v)))
                    .collect(),
            ),
            Value::Bool(_) | Value::Null => value.clone(),
        }
    }
}

/// How one secret may be written in output.
fn written(secret: &str) -> Vec<Zeroizing<String>> {
    let json = Zeroizing::new(serde_json::to_string(secret).unwrap_or_default());
    // Without the quotes around it.
    let json = Zeroizing::new(
        json.strip_prefix('"')
            .and_then(|rest| rest.strip_suffix('"'))
            .unwrap_or(secret)
            .to_owned(),
    );
    let backslashed = Zeroizing::new(secret.replace('\\', "\\\\"));
    vec![
        Zeroizing::new(secret.to_owned()),
        ascii(&json),
        json,
        Zeroizing::new(backslashed.replace('\'', "\\'")),
        backslashed,
        // `| quote`, the shell's way.
        Zeroizing::new(secret.replace('\'', "'\"'\"'")),
    ]
}

/// Non-ASCII as `\uXXXX`, which is how Ansible prints JSON.
fn ascii(json: &str) -> Zeroizing<String> {
    let mut out = Zeroizing::new(String::new());
    for c in json.chars() {
        if c.is_ascii() {
            out.push(c);
        } else {
            for unit in c.encode_utf16(&mut [0; 2]) {
                out.push_str(&format!("\\u{unit:04x}"));
            }
        }
    }
    out
}

/// `text` with every secret value replaced by `MASK`.
pub fn mask(text: &str, secrets: &[&str]) -> String {
    Masker::new(secrets).text(text)
}

#[cfg(test)]
#[path = "tests/masking.rs"]
mod tests;
