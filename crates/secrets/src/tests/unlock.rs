use crate::{MemorySecrets, Sealer, SecretStore, UnlockError, unlock, unlock::ENVELOPE_ACCOUNT};
use vantly_platform::EnclaveError;
use zeroize::Zeroizing;

/// XOR "sealing" with a prompt counter; `deny` simulates a cancelled prompt.
struct FakeSealer {
    prompts: std::sync::atomic::AtomicUsize,
    deny: bool,
}

impl FakeSealer {
    fn new(deny: bool) -> Self {
        Self {
            prompts: Default::default(),
            deny,
        }
    }
    fn prompts(&self) -> usize {
        self.prompts.load(std::sync::atomic::Ordering::SeqCst)
    }
}

impl Sealer for FakeSealer {
    fn available(&self) -> bool {
        true
    }
    fn seal(&self, data: &[u8]) -> Result<Vec<u8>, EnclaveError> {
        Ok(data.iter().map(|b| b ^ 0x5a).collect())
    }
    fn open(&self, envelope: &[u8], _reason: &str) -> Result<Zeroizing<Vec<u8>>, EnclaveError> {
        self.prompts
            .fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        if self.deny {
            return Err(EnclaveError::Cancelled);
        }
        Ok(Zeroizing::new(envelope.iter().map(|b| b ^ 0x5a).collect()))
    }
}

#[test]
fn first_unlock_creates_a_key_that_later_unlocks_reproduce() {
    let sealer = FakeSealer::new(false);
    let secrets = MemorySecrets::default();

    let first = unlock(&sealer, &secrets, false, "test").unwrap();
    assert_eq!(sealer.prompts(), 1, "first run still asks for the user");
    assert!(secrets.get(ENVELOPE_ACCOUNT).unwrap().is_some());

    let again = unlock(&sealer, &secrets, true, "test").unwrap();
    assert_eq!(first.bytes(), again.bytes());
}

#[test]
fn cancelled_prompt_stores_nothing() {
    let secrets = MemorySecrets::default();
    let result = unlock(&FakeSealer::new(true), &secrets, false, "test");
    assert!(matches!(result, Err(UnlockError::Denied(_))));
    assert!(secrets.get(ENVELOPE_ACCOUNT).unwrap().is_none());
}

#[test]
fn missing_envelope_with_existing_keys_is_reported_not_replaced() {
    let secrets = MemorySecrets::default();
    let result = unlock(&FakeSealer::new(false), &secrets, true, "test");
    assert_eq!(result.err(), Some(UnlockError::Lost));
    assert!(secrets.get(ENVELOPE_ACCOUNT).unwrap().is_none());
}
