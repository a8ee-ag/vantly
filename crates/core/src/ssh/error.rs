//! What can go wrong with an SSH session, and how it reads in the interface.

use thiserror::Error;
use vantly_i18n::{Message, Text};

#[derive(Clone, Debug, Error, PartialEq, Eq)]
pub enum SshError {
    #[error("server {0} is unreachable: {1}")]
    Unreachable(String, String),
    #[error("no answer in {0} s")]
    Timeout(u64),
    #[error("unknown host key {fingerprint}")]
    HostUnknown { fingerprint: String },
    #[error("host key changed: expected {expected}, got {actual}")]
    HostChanged { expected: String, actual: String },
    #[error("the server rejected the key")]
    AuthRejected,
    #[error("no SSH key chosen for the server")]
    NoKey,
    #[error("handshake failed")]
    Handshake,
    #[error("SSH error: {0}")]
    Protocol(String),
}

impl From<&SshError> for Message {
    fn from(error: &SshError) -> Self {
        match error {
            SshError::Unreachable(host, reason) => Message::from(Text::SshUnreachable)
                .with("host", host.as_str())
                .with("reason", reason.as_str()),
            SshError::Timeout(secs) => Message::from(Text::SshTimeout).with("secs", *secs),
            SshError::HostUnknown { .. } => Text::SshHostUnknown.into(),
            SshError::HostChanged { expected, actual } => Message::from(Text::SshHostChanged)
                .with("expected", expected.as_str())
                .with("actual", actual.as_str()),
            SshError::AuthRejected => Text::SshAuthRejected.into(),
            SshError::NoKey => Text::SshNoKey.into(),
            SshError::Handshake => Text::SshHandshake.into(),
            SshError::Protocol(reason) => {
                Message::from(Text::SshProtocol).with("reason", reason.as_str())
            }
        }
    }
}
vantly_i18n::owned_message!(SshError);
