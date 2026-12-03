//! Sealed files, owner-only permissions and the one-time migration.

use crate::storage::{JsonFile, StoreError, forget_sealed, migrate};
use std::{fs, path::Path};
use vantly_secrets::{MemorySecrets, SealMark, SessionKey, is_sealed_file};

const SERVERS: &str = r#"{"version":1,"items":[{"host":"10.0.0.5","host_key":"SHA256:pin"}]}"#;

/// On Windows `vantly-platform` checks the access lists itself.
#[cfg(unix)]
fn assert_mode(path: &Path, expected: u32) {
    use std::os::unix::fs::PermissionsExt;
    let mode = fs::metadata(path).unwrap().permissions().mode();
    assert_eq!(mode & 0o777, expected);
}

#[cfg(not(unix))]
fn assert_mode(_path: &Path, _expected: u32) {}

#[test]
fn sealed_files_are_private_and_unreadable_without_the_key() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("data").join("servers.json");
    let session = SessionKey::generate();
    let file = JsonFile::at(path.clone(), 1).sealed(&session);
    file.save(&["10.0.0.5".to_owned()]).unwrap();

    let raw = fs::read(&path).unwrap();
    assert!(is_sealed_file(&raw));
    assert!(!raw.windows(8).any(|w| w == b"10.0.0.5"));
    assert_mode(&path, 0o600);
    assert_mode(path.parent().unwrap(), 0o700);
    assert_eq!(file.load::<String>().unwrap(), vec!["10.0.0.5".to_owned()]);

    let other = JsonFile::at(path.clone(), 1).sealed(&SessionKey::generate());
    assert!(matches!(
        other.load::<String>(),
        Err(StoreError::Unreadable)
    ));
    // A sealed file moved under another name does not open either.
    let moved = dir.path().join("data").join("keys.json");
    fs::copy(&path, &moved).unwrap();
    let moved = JsonFile::at(moved, 1).sealed(&session);
    assert!(matches!(
        moved.load::<String>(),
        Err(StoreError::Unreadable)
    ));
}

#[test]
fn a_plain_file_where_a_sealed_one_belongs_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("servers.json");
    fs::write(&path, SERVERS).unwrap();
    let file = JsonFile::at(path, 1).sealed(&SessionKey::generate());
    assert!(matches!(
        file.load::<serde_json::Value>(),
        Err(StoreError::NotSealed)
    ));
}

#[test]
fn migration_seals_plain_files_once_and_keeps_their_content() {
    let dir = tempfile::tempdir().unwrap();
    let session = SessionKey::generate();
    let secrets = MemorySecrets::default();
    fs::write(dir.path().join("servers.json"), SERVERS).unwrap();
    fs::write(
        dir.path().join("settings.json"),
        r#"{"version":1,"value":{}}"#,
    )
    .unwrap();
    #[cfg(unix)]
    fs::set_permissions(
        dir.path(),
        std::os::unix::fs::PermissionsExt::from_mode(0o755),
    )
    .unwrap();

    assert_eq!(
        migrate(dir.path(), &session, &secrets).unwrap(),
        vec!["servers.json"]
    );
    let servers = dir.path().join("servers.json");
    assert!(is_sealed_file(&fs::read(&servers).unwrap()));
    let sealed = JsonFile::at(servers.clone(), 1).sealed(&session);
    let expected: serde_json::Value = serde_json::from_str(SERVERS).unwrap();
    assert_eq!(
        sealed.load::<serde_json::Value>().unwrap(),
        expected["items"].as_array().unwrap().clone()
    );
    // Settings stay plain but private; the folder is private.
    let settings = dir.path().join("settings.json");
    assert!(!is_sealed_file(&fs::read(&settings).unwrap()));
    assert_mode(&settings, 0o600);
    assert_mode(dir.path(), 0o700);
    assert_eq!(SealMark::new(&secrets).is_set(&session), Ok(true));

    assert!(migrate(dir.path(), &session, &secrets).unwrap().is_empty());
}

#[test]
fn after_sealing_a_plain_file_is_refused_not_trusted() {
    let dir = tempfile::tempdir().unwrap();
    let session = SessionKey::generate();
    let secrets = MemorySecrets::default();
    // Fresh install: nothing to seal, the mark is set anyway.
    assert!(migrate(dir.path(), &session, &secrets).unwrap().is_empty());

    // Someone drops a plain list with their own pinned host key.
    let path = dir.path().join("servers.json");
    fs::write(&path, SERVERS).unwrap();
    let error = migrate(dir.path(), &session, &secrets).unwrap_err();
    assert_eq!(error.file, Some("servers.json"));
    assert!(matches!(error.error, StoreError::NotSealed));
    assert_eq!(fs::read_to_string(&path).unwrap(), SERVERS);
}

#[test]
fn a_sealed_neighbour_counts_as_sealed_even_without_the_mark() {
    let dir = tempfile::tempdir().unwrap();
    let session = SessionKey::generate();
    let secrets = MemorySecrets::default();
    JsonFile::at(dir.path().join("keys.json"), 1)
        .sealed(&session)
        .save::<String>(&[])
        .unwrap();
    fs::write(dir.path().join("servers.json"), SERVERS).unwrap();
    let error = migrate(dir.path(), &session, &secrets).unwrap_err();
    assert!(matches!(error.error, StoreError::NotSealed));
}

#[test]
fn a_damaged_plain_file_is_reported_and_left_alone() {
    let dir = tempfile::tempdir().unwrap();
    let session = SessionKey::generate();
    let secrets = MemorySecrets::default();
    let path = dir.path().join("forwards.json");
    fs::write(&path, "{ not json").unwrap();
    let error = migrate(dir.path(), &session, &secrets).unwrap_err();
    assert_eq!(error.file, Some("forwards.json"));
    assert!(matches!(error.error, StoreError::Corrupt(_)));
    assert_eq!(fs::read_to_string(&path).unwrap(), "{ not json");
    assert_eq!(SealMark::new(&secrets).is_set(&session), Ok(false));
}

#[test]
fn forgetting_a_lost_session_removes_only_sealed_files() {
    let dir = tempfile::tempdir().unwrap();
    let session = SessionKey::generate();
    let secrets = MemorySecrets::default();
    fs::write(dir.path().join("servers.json"), SERVERS).unwrap();
    migrate(dir.path(), &session, &secrets).unwrap();
    fs::write(dir.path().join("settings.json"), "{}").unwrap();

    forget_sealed(dir.path(), &secrets).unwrap();
    assert!(!dir.path().join("servers.json").exists());
    assert!(dir.path().join("settings.json").exists());
    assert_eq!(SealMark::new(&secrets).is_set(&session), Ok(false));
}

fn leftovers(dir: &Path) -> Vec<String> {
    fs::read_dir(dir)
        .unwrap()
        .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
        .filter(|name| name.ends_with(".tmp"))
        .collect()
}

// Windows asks for an administrator to make a link.
#[cfg(unix)]
#[test]
fn saving_leaves_no_temp_file_and_follows_no_planted_symlink() {
    let dir = tempfile::tempdir().unwrap();
    let outside = tempfile::tempdir().unwrap();
    let victim = outside.path().join("victim");
    fs::write(&victim, "keep").unwrap();
    // The old fixed temp name, planted as a symlink to a file elsewhere.
    std::os::unix::fs::symlink(&victim, dir.path().join("servers.json.tmp")).unwrap();

    let path = dir.path().join("servers.json");
    let file = JsonFile::at(path.clone(), 1).sealed(&SessionKey::generate());
    file.save(&["a".to_owned()]).unwrap();
    file.save(&["b".to_owned()]).unwrap();
    assert_eq!(file.load::<String>().unwrap(), vec!["b".to_owned()]);
    assert_eq!(fs::read_to_string(&victim).unwrap(), "keep");
    assert!(fs::symlink_metadata(&path).unwrap().file_type().is_file());
    assert_eq!(leftovers(dir.path()), vec!["servers.json.tmp".to_owned()]);
}

#[test]
fn a_failed_save_removes_its_temp_file() {
    let dir = tempfile::tempdir().unwrap();
    // A non-empty folder where the file belongs: the rename fails.
    let path = dir.path().join("servers.json");
    fs::create_dir(&path).unwrap();
    fs::write(path.join("x"), "").unwrap();
    let file = JsonFile::at(path, 1);
    assert!(matches!(
        file.save(&["a".to_owned()]),
        Err(StoreError::Io(_))
    ));
    assert!(leftovers(dir.path()).is_empty());
}
