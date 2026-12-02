//! Interface texts for errors from `vantly-platform` and `vantly-secrets`.
//! They live here, next to `Message`: Rust lets only the crate of the type or
//! of `Message` write these conversions.

use crate::{Message, Text};
use vantly_platform::EnclaveError;
use vantly_secrets::{AgentError, KeyError, SecretError, UnlockError};

impl From<&SecretError> for Message {
    fn from(error: &SecretError) -> Self {
        match error {
            SecretError::Corrupt => Text::SecretCorrupt.into(),
            SecretError::Keychain(reason) => {
                Message::from(Text::SecretKeychain).with("reason", reason.as_str())
            }
            SecretError::Missing => Text::SecretMissing.into(),
        }
    }
}

impl From<&KeyError> for Message {
    fn from(error: &KeyError) -> Self {
        match error {
            KeyError::NeedsPassphrase => Text::KeyNeedsPassphrase.into(),
            KeyError::WrongPassphrase => Text::KeyWrongPassphrase.into(),
            KeyError::Invalid => Text::KeyInvalid.into(),
            KeyError::PublicKeyGiven => Text::KeyPublicGiven.into(),
            KeyError::Unsupported(kind) => {
                Message::from(Text::KeyUnsupported).with("kind", kind.as_str())
            }
            KeyError::TooLarge => Text::KeyTextTooLarge.into(),
            KeyError::CostlyKdf => Text::KeyKdfTooCostly.into(),
        }
    }
}

impl From<&UnlockError> for Message {
    fn from(error: &UnlockError) -> Self {
        match error {
            UnlockError::Unavailable => Text::UnlockUnavailable.into(),
            UnlockError::Denied(error) => error.into(),
            UnlockError::Secret(error) => error.into(),
            UnlockError::Corrupt => Text::UnlockCorrupt.into(),
            UnlockError::Lost => Text::UnlockLost.into(),
        }
    }
}

impl From<&EnclaveError> for Message {
    fn from(error: &EnclaveError) -> Self {
        match error {
            EnclaveError::Cancelled => Text::UnlockCancelled.into(),
            EnclaveError::Lockout => Text::TouchIdLockout.into(),
            EnclaveError::MacOnly => Text::EnclaveMacOnly.into(),
            EnclaveError::System(reason) => Message::raw(reason.clone()),
        }
    }
}

impl From<&AgentError> for Message {
    fn from(error: &AgentError) -> Self {
        match error {
            AgentError::Start(reason) => {
                Message::from(Text::AgentStartFailed).with("reason", reason.as_str())
            }
        }
    }
}

crate::owned_message!(SecretError, KeyError, UnlockError, EnclaveError, AgentError);
