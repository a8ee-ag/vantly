use super::{
    MAX_NAME, MAX_TEXT, Playbook, PlaybookError, PlaybookStore, check_name, check_playbooks,
    check_text, export_all, export_one, import_dir, import_file, unique_name,
};
use crate::storage::StoreError;
use vantly_secrets::SessionKey;

const PLAY: &str = "- hosts: all\n  gather_facts: false\n  tasks:\n    - raw: uptime\n";

fn playbook(id: &str, name: &str) -> Playbook {
    Playbook {
        id: id.into(),
        name: name.into(),
        text: PLAY.into(),
        updated: 0,
    }
}

#[test]
fn names_and_texts_are_checked() {
    assert_eq!(
        check_name("  Обновить docker  "),
        Ok("Обновить docker".into())
    );
    assert_eq!(check_name("   "), Err(PlaybookError::Name));
    assert_eq!(check_name("a\nb"), Err(PlaybookError::Name));
    assert_eq!(check_name(&"я".repeat(MAX_NAME)), Ok("я".repeat(MAX_NAME)));
    assert_eq!(
        check_name(&"я".repeat(MAX_NAME + 1)),
        Err(PlaybookError::Name)
    );

    assert_eq!(check_text(PLAY), Ok(()));
    assert_eq!(check_text("a:\r\n\tb\n"), Ok(()));
    assert_eq!(check_text(" \n "), Err(PlaybookError::Empty));
    assert_eq!(check_text("\u{0}ELF"), Err(PlaybookError::NotText));
    assert_eq!(
        check_text(&"a".repeat(MAX_TEXT + 1)),
        Err(PlaybookError::TooLarge)
    );
}

#[test]
fn a_bad_list_is_refused_with_the_entry_number() {
    assert_eq!(
        check_playbooks(&[playbook("a", "x"), playbook("b", "y")]),
        Ok(())
    );
    assert_eq!(
        check_playbooks(&[playbook("a", "x"), playbook("a", "y")]),
        Err((1, PlaybookError::Id))
    );
    assert_eq!(
        check_playbooks(&[playbook("a/b", "x")]),
        Err((0, PlaybookError::Id))
    );
    let mut empty = playbook("a", "x");
    empty.text = String::new();
    assert_eq!(check_playbooks(&[empty]), Err((0, PlaybookError::Empty)));
}

#[test]
fn imports_never_hide_an_existing_name() {
    let list = [playbook("a", "deploy"), playbook("b", "deploy (2)")];
    assert_eq!(unique_name(&list, "state"), "state");
    assert_eq!(unique_name(&list, "deploy"), "deploy (3)");
}

#[test]
fn the_store_is_sealed_and_checks_what_it_loads() {
    let dir = tempfile::tempdir().unwrap();
    let session = SessionKey::generate();
    let store = PlaybookStore::at(dir.path().join("playbooks.json"), &session);
    assert_eq!(store.load().unwrap(), []);
    let list = vec![playbook("a", "state"), playbook("b", "deploy")];
    store.save(&list).unwrap();
    assert_eq!(store.load().unwrap(), list);
    let raw = std::fs::read(dir.path().join("playbooks.json")).unwrap();
    assert!(!String::from_utf8_lossy(&raw).contains("gather_facts"));

    // A list that fails the rules is not loaded.
    store
        .save(&[playbook("a", "x"), playbook("a", "y")])
        .unwrap();
    assert!(matches!(store.load(), Err(StoreError::Invalid(_))));
    // Another session key cannot open it.
    let other = PlaybookStore::at(dir.path().join("playbooks.json"), &SessionKey::generate());
    assert!(other.load().is_err());
}

#[test]
fn files_and_folders_import() {
    let dir = tempfile::tempdir().unwrap();
    let path = |name: &str| dir.path().join(name);
    std::fs::write(path("state.yml"), PLAY).unwrap();
    std::fs::write(path("setup-proxy.yaml"), PLAY).unwrap();
    std::fs::write(path("binary.yml"), [0u8, 1, 2, 255]).unwrap();
    std::fs::write(path("notes.txt"), "not a playbook").unwrap();
    std::fs::write(path(".hidden.yml"), PLAY).unwrap();
    std::fs::create_dir(path("folder.yml")).unwrap();

    assert_eq!(
        import_file(&path("state.yml")),
        Ok(("state".into(), PLAY.into()))
    );
    assert_eq!(
        import_file(&path("binary.yml")),
        Err(PlaybookError::NotText)
    );
    assert!(matches!(
        import_file(&path("missing.yml")),
        Err(PlaybookError::Io(_))
    ));

    let (good, bad) = import_dir(dir.path()).unwrap();
    let names: Vec<&str> = good.iter().map(|(name, _)| name.as_str()).collect();
    assert_eq!(names, ["setup-proxy", "state"]);
    assert_eq!(bad, [("binary.yml".to_owned(), PlaybookError::NotText)]);
}

#[test]
fn exports_never_replace_files_and_are_private() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("state.yml"), "mine").unwrap();
    let list = [
        playbook("a", "state"),
        playbook("b", "Обновить / docker"),
        playbook("c", "state"),
    ];
    let written = export_all(&list, dir.path()).unwrap();
    let names: Vec<String> = written
        .iter()
        .map(|p| p.file_name().unwrap().to_string_lossy().into_owned())
        .collect();
    assert_eq!(names, ["state-2.yml", "docker.yml", "state-3.yml"]);
    // The file that was there stays as it was.
    assert_eq!(
        std::fs::read_to_string(dir.path().join("state.yml")).unwrap(),
        "mine"
    );
    for path in &written {
        assert_eq!(std::fs::read_to_string(path).unwrap(), PLAY);
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = std::fs::metadata(path).unwrap().permissions().mode();
            assert_eq!(mode & 0o777, 0o600);
        }
    }

    let chosen = dir.path().join("chosen.yml");
    std::fs::write(&chosen, "old").unwrap();
    export_one(&list[0], &chosen).unwrap();
    assert_eq!(std::fs::read_to_string(&chosen).unwrap(), PLAY);
}
