use crate::{
    MemorySecrets, SealMark, SecretError, SessionKey, is_sealed_file, open_file, seal_file,
};

const JSON: &[u8] = br#"{"version":1,"items":[{"host":"10.0.0.5"}]}"#;

#[test]
fn sealed_files_hide_content_and_open_only_under_their_name() {
    let session = SessionKey::generate();
    let sealed = seal_file(&session, "servers.json", JSON);
    assert!(is_sealed_file(&sealed));
    assert!(!is_sealed_file(JSON));
    assert!(!sealed.windows(8).any(|w| w == b"10.0.0.5"));
    assert_eq!(
        open_file(&session, "servers.json", &sealed)
            .unwrap()
            .as_slice(),
        JSON
    );
    // Swapped onto another file, opened with another session or edited: refused.
    assert_eq!(
        open_file(&session, "keys.json", &sealed).err(),
        Some(SecretError::Corrupt)
    );
    assert_eq!(
        open_file(&SessionKey::generate(), "servers.json", &sealed).err(),
        Some(SecretError::Corrupt)
    );
    let mut edited = sealed.clone();
    *edited.last_mut().unwrap() ^= 1;
    assert_eq!(
        open_file(&session, "servers.json", &edited).err(),
        Some(SecretError::Corrupt)
    );
    assert_eq!(
        open_file(&session, "servers.json", JSON).err(),
        Some(SecretError::Corrupt)
    );
}

#[test]
fn seal_mark_belongs_to_the_session_key() {
    let store = MemorySecrets::default();
    let session = SessionKey::generate();
    let mark = SealMark::new(&store);
    assert_eq!(mark.is_set(&session), Ok(false));
    mark.set(&session).unwrap();
    assert_eq!(mark.is_set(&session), Ok(true));
    assert_eq!(
        mark.is_set(&SessionKey::generate()),
        Err(SecretError::Corrupt)
    );
    mark.clear().unwrap();
    assert_eq!(mark.is_set(&session), Ok(false));
}
