//! The library keeps public facts on disk; private keys go to `vantly-secrets`.

use crate::{
    keys::{
        KeyEntry, KeyLibrary, LibraryError, Origin,
        library::{forget_lost_in, has_saved_keys_in},
    },
    servers::Server,
    storage::JsonFile,
};
use vantly_secrets::{Keyring, MemorySecrets, SecretStore, SessionKey};

// Throwaway test keys, shared with `vantly-secrets`.
const ED25519_ENCRYPTED: &str =
    include_str!("../../../../secrets/src/tests/fixtures/ed25519_encrypted");
const RSA: &str = include_str!("../../../../secrets/src/tests/fixtures/rsa");

struct Fixture {
    _dir: tempfile::TempDir,
    file: JsonFile,
    secrets: MemorySecrets,
    session: SessionKey,
}

fn fixture() -> Fixture {
    let dir = tempfile::tempdir().unwrap();
    let session = SessionKey::generate();
    let file = JsonFile::at(dir.path().join("keys.json"), 1).sealed(&session);
    Fixture {
        _dir: dir,
        file,
        secrets: MemorySecrets::default(),
        session,
    }
}

#[test]
fn library_keeps_only_public_facts_on_disk() {
    let f = fixture();
    let library = KeyLibrary {
        file: &f.file,
        secrets: &f.secrets,
    };
    let entry = library
        .import(
            &f.session,
            " основной ",
            ED25519_ENCRYPTED,
            Some("test-passphrase"),
        )
        .unwrap();
    assert_eq!(
        (entry.name.as_str(), entry.origin),
        ("основной", Origin::Imported)
    );

    // On disk: sealed, so neither the key nor even its fingerprint shows.
    let on_disk = std::fs::read(f.file.path()).unwrap();
    let shows = |text: &str| on_disk.windows(text.len()).any(|w| w == text.as_bytes());
    assert!(!shows(&entry.fingerprint));
    assert!(!shows("PRIVATE KEY"));
    assert_eq!(library.entries().unwrap(), vec![entry.clone()]);

    let signer = Keyring::new(&f.secrets)
        .signer(&f.session, &entry.id)
        .unwrap();
    assert_eq!(
        signer
            .public_key()
            .fingerprint(russh::keys::HashAlg::Sha256)
            .to_string(),
        entry.fingerprint
    );
}

#[test]
fn duplicates_are_refused() {
    let f = fixture();
    let library = KeyLibrary {
        file: &f.file,
        secrets: &f.secrets,
    };
    library.import(&f.session, "one", RSA, None).unwrap();
    assert!(matches!(
        library.import(&f.session, "two", RSA, None),
        Err(LibraryError::Duplicate(name)) if name == "one"
    ));
}

#[test]
fn keys_in_use_cannot_be_removed() {
    let f = fixture();
    let library = KeyLibrary {
        file: &f.file,
        secrets: &f.secrets,
    };
    let entry = library.generate(&f.session, "new").unwrap();
    let server = Server {
        id: "s".into(),
        name: "my-server".into(),
        host: "example.com".into(),
        port: 22,
        user: "root".into(),
        production: true,
        key_id: Some(entry.id.clone()),
        host_key: None,
        groups: Vec::new(),
    };

    assert!(matches!(
        library.remove(&entry.id, std::slice::from_ref(&server)),
        Err(LibraryError::InUse(names)) if names == "my-server"
    ));
    library.remove(&entry.id, &[]).unwrap();
    assert!(library.entries().unwrap().is_empty());
    assert_eq!(
        f.secrets.get(&format!("ssh-key:{}", entry.id)).unwrap(),
        None
    );
}

fn accounts(names: &[&str]) -> Vec<String> {
    names.iter().map(|name| (*name).to_owned()).collect()
}

#[test]
fn forgetting_a_lost_session_removes_every_listed_key_even_unnamed_ones() {
    let f = fixture();
    let library = KeyLibrary {
        file: &f.file,
        secrets: &f.secrets,
    };
    let entry = library.generate(&f.session, "named").unwrap();
    // Left behind by an earlier failure: no list names it.
    f.secrets.put("ssh-key:orphan", b"sealed").unwrap();
    let listed = accounts(&[&format!("ssh-key:{}", entry.id), "ssh-key:orphan"]);

    forget_lost_in(Some(f._dir.path()), &f.secrets, &listed).unwrap();

    assert_eq!(
        f.secrets.get(&format!("ssh-key:{}", entry.id)).unwrap(),
        None
    );
    assert_eq!(f.secrets.get("ssh-key:orphan").unwrap(), None);
    assert!(!f.file.path().exists(), "the sealed list goes too");
}

#[test]
fn forgetting_stops_when_the_session_key_is_back() {
    let f = fixture();
    let library = KeyLibrary {
        file: &f.file,
        secrets: &f.secrets,
    };
    let entry = library.generate(&f.session, "kept").unwrap();
    let account = format!("ssh-key:{}", entry.id);
    // Unlock saw "not found", but asked again the envelope is there.
    f.secrets.put("session-envelope", b"envelope").unwrap();

    for listed in [
        accounts(&[&account]),
        accounts(&[&account, "session-envelope"]),
    ] {
        assert!(matches!(
            forget_lost_in(Some(f._dir.path()), &f.secrets, &listed),
            Err(LibraryError::SessionKeyFound)
        ));
    }
    assert!(f.secrets.get(&account).unwrap().is_some());
    assert!(f.file.path().exists());
}

#[test]
fn forgetting_empties_a_damaged_plain_list() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("keys.json");
    std::fs::write(&path, "{ not json").unwrap();
    let secrets = MemorySecrets::default();
    secrets.put("ssh-key:a", b"sealed").unwrap();

    forget_lost_in(Some(dir.path()), &secrets, &accounts(&["ssh-key:a"])).unwrap();

    assert_eq!(secrets.get("ssh-key:a").unwrap(), None);
    assert!(JsonFile::at(path, 1).load::<KeyEntry>().unwrap().is_empty());
}

#[test]
fn saved_keys_check_reports_read_errors_instead_of_no() {
    let dir = tempfile::tempdir().unwrap();
    assert!(!has_saved_keys_in(dir.path()).unwrap(), "first run");

    let path = dir.path().join("keys.json");
    std::fs::write(&path, "{ not json").unwrap();
    assert!(has_saved_keys_in(dir.path()).is_err(), "damaged list");

    std::fs::remove_file(&path).unwrap();
    // A folder where the file belongs: reading fails with something other than "not found".
    std::fs::create_dir(&path).unwrap();
    assert!(has_saved_keys_in(dir.path()).is_err(), "unreadable list");

    std::fs::remove_dir(&path).unwrap();
    let f = fixture();
    KeyLibrary {
        file: &f.file,
        secrets: &f.secrets,
    }
    .generate(&f.session, "one")
    .unwrap();
    assert!(has_saved_keys_in(f._dir.path()).unwrap(), "sealed list");
}
