use crate::{SecretError, SessionKey, seal};

#[test]
fn sealed_secrets_are_bound_to_session_key_and_id() {
    let key = SessionKey::generate();
    let sealed = seal::seal(&key, "a", b"secret");
    assert_eq!(&*seal::open(&key, "a", &sealed).unwrap(), b"secret");
    assert!(!sealed.windows(6).any(|w| w == b"secret"));
    assert_eq!(
        seal::open(&key, "b", &sealed).err(),
        Some(SecretError::Corrupt)
    );
    assert_eq!(
        seal::open(&SessionKey::generate(), "a", &sealed).err(),
        Some(SecretError::Corrupt)
    );
}
