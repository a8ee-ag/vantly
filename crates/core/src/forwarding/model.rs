//! Forwarding rules and their validation; stored in `forwards.json`.

use crate::storage::JsonFile;
use serde::{Deserialize, Serialize};
use thiserror::Error;
use vantly_i18n::{Message, Text};

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "lowercase")]
pub enum Kind {
    /// A port on the Mac reaches `remote_host:remote_port` as the server sees it.
    Local {
        local_port: u16,
        remote_host: String,
        remote_port: u16,
    },
    /// A port on the server's loopback reaches `local_host:local_port` on the Mac.
    Remote {
        remote_port: u16,
        local_host: String,
        local_port: u16,
    },
    /// A SOCKS5 proxy on the Mac; connections leave from the server.
    Socks { local_port: u16 },
}

impl Kind {
    pub fn label(&self) -> Text {
        match self {
            Self::Local { .. } => Text::ForwardLocal,
            Self::Remote { .. } => Text::ForwardRemote,
            Self::Socks { .. } => Text::ForwardSocks,
        }
    }

    /// One line for the list, e.g. "15432 → localhost:5432".
    pub fn summary(&self) -> Message {
        match self {
            Self::Local {
                local_port,
                remote_host,
                remote_port,
            } => Message::raw(format!(
                "{local_port} → {}:{remote_port}",
                bracketed(remote_host)
            )),
            Self::Remote {
                remote_port,
                local_host,
                local_port,
            } => Message::from(Text::ForwardRemoteSummary)
                .with("remote", *remote_port)
                .with("target", format!("{}:{local_port}", bracketed(local_host))),
            Self::Socks { local_port } => {
                Message::from(Text::ForwardSocksSummary).with("port", *local_port)
            }
        }
    }

    /// The port this rule takes on the Mac, if any.
    pub fn mac_port(&self) -> Option<u16> {
        match self {
            Self::Local { local_port, .. } | Self::Socks { local_port } => Some(*local_port),
            Self::Remote { .. } => None,
        }
    }

    /// The port this rule takes on the server, if any.
    pub fn server_port(&self) -> Option<u16> {
        match self {
            Self::Remote { remote_port, .. } => Some(*remote_port),
            _ => None,
        }
    }
}

/// `::1` reads as `[::1]` next to a port.
fn bracketed(host: &str) -> String {
    if host.contains(':') {
        format!("[{host}]")
    } else {
        host.to_owned()
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Rule {
    pub id: String,
    pub name: String,
    pub server_id: String,
    pub kind: Kind,
    /// Started on unlock without a click.
    #[serde(default)]
    pub autostart: bool,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum KindChoice {
    #[default]
    Local,
    Remote,
    Socks,
}

/// What the form holds: text as typed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RuleDraft {
    pub name: String,
    pub server_id: Option<String>,
    pub kind: KindChoice,
    pub local_port: String,
    pub remote_host: String,
    pub remote_port: String,
    pub local_host: String,
    pub autostart: bool,
}

impl Default for RuleDraft {
    fn default() -> Self {
        Self {
            name: String::new(),
            server_id: None,
            kind: KindChoice::Local,
            local_port: String::new(),
            remote_host: "localhost".into(),
            remote_port: String::new(),
            local_host: "localhost".into(),
            autostart: false,
        }
    }
}

impl From<&Rule> for RuleDraft {
    fn from(rule: &Rule) -> Self {
        let base = Self {
            name: rule.name.clone(),
            server_id: Some(rule.server_id.clone()),
            autostart: rule.autostart,
            ..Self::default()
        };
        match &rule.kind {
            Kind::Local {
                local_port,
                remote_host,
                remote_port,
            } => Self {
                kind: KindChoice::Local,
                local_port: local_port.to_string(),
                remote_host: remote_host.clone(),
                remote_port: remote_port.to_string(),
                ..base
            },
            Kind::Remote {
                remote_port,
                local_host,
                local_port,
            } => Self {
                kind: KindChoice::Remote,
                remote_port: remote_port.to_string(),
                local_host: local_host.clone(),
                local_port: local_port.to_string(),
                ..base
            },
            Kind::Socks { local_port } => Self {
                kind: KindChoice::Socks,
                local_port: local_port.to_string(),
                ..base
            },
        }
    }
}

/// The field is named by its form label.
#[derive(Debug, Error, PartialEq, Eq)]
pub enum RuleError {
    #[error("invalid name")]
    Name,
    #[error("no server chosen")]
    Server,
    #[error("invalid port: {0:?}")]
    Port(Text),
    #[error("invalid host: {0:?}")]
    Host(Text),
    #[error("mac port {0} taken by {1}")]
    MacPortTaken(u16, String),
    #[error("server port {0} taken by {1}")]
    ServerPortTaken(u16, String),
    #[error("the same rule id twice")]
    Duplicate,
}

impl From<&RuleError> for Message {
    fn from(error: &RuleError) -> Self {
        match error {
            RuleError::Name => Text::InvalidName.into(),
            RuleError::Server => Text::ForwardChooseServer.into(),
            RuleError::Port(field) => Message::from(Text::ForwardBadPort).with("field", *field),
            RuleError::Host(field) => Message::from(Text::ForwardBadHost).with("field", *field),
            RuleError::MacPortTaken(port, rule) => Message::from(Text::ForwardMacPortTaken)
                .with("port", *port)
                .with("rule", rule.as_str()),
            RuleError::ServerPortTaken(port, rule) => Message::from(Text::ForwardServerPortTaken)
                .with("port", *port)
                .with("rule", rule.as_str()),
            RuleError::Duplicate => Text::ForwardRuleDuplicate.into(),
        }
    }
}
vantly_i18n::owned_message!(RuleError);

fn port(text: &str, field: Text) -> Result<u16, RuleError> {
    text.trim()
        .parse::<u16>()
        .ok()
        .filter(|p| *p > 0)
        .ok_or(RuleError::Port(field))
}

/// A name or an IP address. IPv6 may be typed as `[::1]`, but the SSH server
/// and `TcpStream::connect` want it bare, so the brackets go here. Brackets
/// or a colon mean IPv6 and must make a real address.
fn host(text: &str, field: Text) -> Result<String, RuleError> {
    let text = text.trim();
    let bare = text
        .strip_prefix('[')
        .and_then(|rest| rest.strip_suffix(']'))
        .unwrap_or(text);
    let allowed = |c: char| c.is_ascii_alphanumeric() || ".-_:".contains(c);
    if bare.is_empty() || bare.len() > 253 || !bare.chars().all(allowed) {
        return Err(RuleError::Host(field));
    }
    let ipv6 = bare.parse::<std::net::Ipv6Addr>().is_ok();
    if (bare.contains(':') || bare.len() != text.len()) && !ipv6 {
        return Err(RuleError::Host(field));
    }
    Ok(bare.to_owned())
}

impl RuleDraft {
    /// `others` are the saved rules except this one: ports must not clash.
    pub fn validate(&self, id: String, others: &[Rule]) -> Result<Rule, RuleError> {
        let name = self.name.trim();
        if name.is_empty() || name.chars().count() > 64 || name.chars().any(char::is_control) {
            return Err(RuleError::Name);
        }
        let server_id = self.server_id.clone().ok_or(RuleError::Server)?;
        let kind = match self.kind {
            KindChoice::Local => Kind::Local {
                local_port: port(&self.local_port, Text::FieldMacPort)?,
                remote_host: host(&self.remote_host, Text::FieldServerHost)?,
                remote_port: port(&self.remote_port, Text::FieldServerPort)?,
            },
            KindChoice::Remote => Kind::Remote {
                remote_port: port(&self.remote_port, Text::FieldServerPort)?,
                local_host: host(&self.local_host, Text::FieldMacHost)?,
                local_port: port(&self.local_port, Text::FieldMacPort)?,
            },
            KindChoice::Socks => Kind::Socks {
                local_port: port(&self.local_port, Text::FieldMacPort)?,
            },
        };
        for other in others {
            if let Some(mine) = kind.mac_port()
                && other.kind.mac_port() == Some(mine)
            {
                return Err(RuleError::MacPortTaken(mine, other.name.clone()));
            }
            if let Some(mine) = kind.server_port()
                && other.server_id == server_id
                && other.kind.server_port() == Some(mine)
            {
                return Err(RuleError::ServerPortTaken(mine, other.name.clone()));
            }
        }
        Ok(Rule {
            id,
            name: name.to_owned(),
            server_id,
            kind,
            autostart: self.autostart,
        })
    }
}

/// Rules read from `forwards.json` pass the same checks as the form: a
/// hand-edited or old file could hold port 0 (a random Mac port; for `-R`
/// every incoming connection dropped) or a clash. Returns the usable rules,
/// normalised, and the rest with why; a clash is charged to the later rule.
pub fn check_rules(rules: &[Rule]) -> (Vec<Rule>, Vec<(String, RuleError)>) {
    let mut good = Vec::<Rule>::new();
    let mut bad = Vec::new();
    for rule in rules {
        let duplicate = good.iter().any(|r| r.id == rule.id);
        match RuleDraft::from(rule).validate(rule.id.clone(), &good) {
            Ok(checked) if !duplicate => good.push(checked),
            // The same id twice: switching one would switch both.
            Ok(_) => bad.push((rule.id.clone(), RuleError::Duplicate)),
            Err(error) => bad.push((rule.id.clone(), error)),
        }
    }
    (good, bad)
}

/// `forwards.json`, sealed with the session key.
pub fn rules_file(session: &vantly_secrets::SessionKey) -> Option<JsonFile> {
    JsonFile::sealed_in_data_dir("forwards.json", 1, session)
}
