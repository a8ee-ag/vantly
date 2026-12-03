use super::{
    EXTENSIONS, Installed, OwnAnsible, Progress,
    catalog::{Piece, Place, extension_pieces},
    fetch::{Fetch, sha256, verify},
    install::Work,
    pieces::{BASE, BASE_VERSION},
};
use std::{
    cell::RefCell,
    fs,
    path::Path,
    process::Command,
    sync::atomic::{AtomicBool, Ordering},
};
use vantly_i18n::{Message, Text};

/// A `.tar.gz` with one file, and the catalog entry that names it.
fn piece(dir: &Path, name: &'static str, inside: &str, place: Place) -> &'static Piece {
    let tree = dir.join(format!("tree-{name}"));
    let file = tree.join(inside);
    fs::create_dir_all(file.parent().unwrap()).unwrap();
    fs::write(&file, name).unwrap();
    let archive = dir.join(name);
    let packed = Command::new("/usr/bin/tar")
        .args([
            "-czf",
            archive.to_str().unwrap(),
            "-C",
            tree.to_str().unwrap(),
            ".",
        ])
        .status()
        .unwrap();
    assert!(packed.success());
    Box::leak(Box::new(Piece {
        name,
        url: "https://example.com/none",
        size: fs::metadata(&archive).unwrap().len(),
        sha256: Box::leak(sha256(&archive).unwrap().into_boxed_str()),
        place,
    }))
}

/// Copies from a folder instead of downloading; names in `broken` arrive
/// damaged. Any other catalog file arrives as junk.
struct Folder<'a> {
    dir: &'a Path,
    broken: &'a str,
    asked: RefCell<Vec<&'static str>>,
}

impl Fetch for Folder<'_> {
    fn fetch(
        &self,
        piece: &Piece,
        to: &Path,
        go_on: &mut dyn FnMut(u64) -> bool,
    ) -> Result<(), Message> {
        self.asked.borrow_mut().push(piece.name);
        if !go_on(piece.size) {
            return Err(Text::InstallCancelled.into());
        }
        let mut bytes = fs::read(self.dir.join(piece.name)).unwrap_or_else(|_| b"junk".into());
        if self.broken == piece.name {
            bytes[0] ^= 1;
        }
        fs::write(to, bytes).unwrap();
        Ok(())
    }
}

struct Bench {
    dir: tempfile::TempDir,
    base: Vec<&'static Piece>,
}

impl Bench {
    fn new() -> Self {
        let dir = tempfile::tempdir().unwrap();
        let base = vec![
            piece(dir.path(), "python", "python/bin/python3.14", Place::Root),
            piece(dir.path(), "core", "ansible/__main__.py", Place::Site),
            piece(
                dir.path(),
                "posix",
                "MANIFEST.json",
                Place::Collection("ansible", "posix"),
            ),
        ];
        Self { dir, base }
    }

    fn own(&self) -> OwnAnsible {
        OwnAnsible::at(self.dir.path().join("data/ansible"))
    }

    /// Nothing is left next to the copy.
    fn leftovers(&self) -> Vec<String> {
        fs::read_dir(self.dir.path().join("data"))
            .unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .filter(|name| name != "ansible")
            .collect()
    }

    fn apply(
        &self,
        broken: &str,
        chosen: &[&str],
        attempt: &dyn Fn(&OwnAnsible) -> Result<(), Message>,
        report: &mut dyn FnMut(Progress),
        cancelled: &AtomicBool,
    ) -> Result<(), Message> {
        let chosen: Vec<String> = chosen.iter().map(|c| c.to_string()).collect();
        Work {
            fetch: &Folder {
                dir: self.dir.path(),
                broken,
                asked: RefCell::default(),
            },
            base: &self.base,
            attempt,
            report,
            cancelled,
        }
        .apply(&self.own(), &chosen)
    }

    fn install(&self) -> Result<(), Message> {
        self.apply("", &[], &|_| Ok(()), &mut |_| {}, &AtomicBool::new(false))
    }
}

#[test]
fn the_catalog_is_exact_and_https_only() {
    let all: Vec<String> = EXTENSIONS.iter().map(|e| e.id.to_owned()).collect();
    let pieces: Vec<&Piece> = BASE.iter().copied().chain(extension_pieces(&all)).collect();
    for piece in &pieces {
        assert_eq!(piece.sha256.len(), 64, "{}", piece.name);
        assert!(
            piece
                .sha256
                .bytes()
                .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
        );
        assert!(piece.size > 0);
        assert!(
            [
                "https://files.pythonhosted.org/",
                "https://galaxy.ansible.com/",
                "https://github.com/astral-sh/python-build-standalone/",
            ]
            .iter()
            .any(|site| piece.url.starts_with(site)),
            "{}",
            piece.url
        );
        assert_eq!(
            pieces.iter().filter(|p| p.sha256 == piece.sha256).count(),
            1
        );
    }
    for extension in &EXTENSIONS {
        let main = extension_pieces(&[extension.id.to_owned()])[0];
        let (namespace, name) = extension.id.split_once('.').unwrap();
        assert_eq!(main.place, Place::Collection(namespace, name));
    }
    assert!(extension_pieces(&["unknown.thing".into()]).is_empty());
}

#[test]
fn a_new_copy_is_tried_before_it_takes_its_place() {
    let bench = Bench::new();
    let mut seen = Vec::new();
    bench
        .apply(
            "",
            &[],
            &|fresh| {
                assert!(fresh.python().is_file());
                assert!(!bench.own().root().exists());
                Ok(())
            },
            &mut |progress| seen.push(progress),
            &AtomicBool::new(false),
        )
        .unwrap();
    let own = bench.own();
    let installed = own.installed().unwrap();
    assert!(!installed.outdated());
    assert!(installed.extensions.is_empty());
    assert!(
        own.root()
            .join("python/lib/python3.14/site-packages/ansible/__main__.py")
            .is_file()
    );
    assert!(
        own.root()
            .join("collections/ansible_collections/ansible/posix/MANIFEST.json")
            .is_file()
    );
    assert!(matches!(
        seen[0],
        Progress::Downloading { name: "python", .. }
    ));
    assert!(seen.contains(&Progress::Unpacking("posix")));
    assert_eq!(seen.last(), Some(&Progress::Trying));
    assert!(bench.leftovers().is_empty());
}

#[test]
fn a_changed_file_stops_the_installation_before_anything_is_unpacked() {
    let bench = Bench::new();
    let mut seen = Vec::new();
    let result = bench.apply(
        "posix",
        &[],
        &|_| panic!("nothing may start"),
        &mut |progress| seen.push(progress),
        &AtomicBool::new(false),
    );
    assert_eq!(
        result,
        Err(Message::from(Text::InstallBadSum).with("name", "posix"))
    );
    assert!(!seen.iter().any(|p| matches!(p, Progress::Unpacking(_))));
    assert!(bench.own().installed().is_none());
    assert!(!bench.own().root().exists());
    assert!(bench.leftovers().is_empty());
}

#[test]
fn a_copy_that_does_not_work_or_is_cancelled_is_not_kept() {
    let bench = Bench::new();
    let broken = || Message::raw("no");
    let result = bench.apply(
        "",
        &[],
        &|_| Err(broken()),
        &mut |_| {},
        &AtomicBool::new(false),
    );
    assert_eq!(result, Err(broken()));
    assert!(!bench.own().root().exists());

    let cancelled = AtomicBool::new(false);
    let result = bench.apply(
        "",
        &[],
        &|_| Ok(()),
        &mut |progress| {
            if matches!(progress, Progress::Unpacking("core")) {
                cancelled.store(true, Ordering::SeqCst);
            }
        },
        &cancelled,
    );
    assert_eq!(result, Err(Text::InstallCancelled.into()));
    assert!(!bench.own().root().exists());
    assert!(bench.leftovers().is_empty());
}

#[test]
fn an_outdated_copy_is_replaced_whole_and_kept_on_failure() {
    let bench = Bench::new();
    bench.install().unwrap();
    let own = bench.own();
    own.record()
        .save_value(&Some(Installed {
            base: "older".into(),
            extensions: Vec::new(),
        }))
        .unwrap();
    fs::write(own.root().join("mark"), "old").unwrap();
    assert!(own.installed().unwrap().outdated());

    let failed = bench.apply(
        "core",
        &[],
        &|_| Ok(()),
        &mut |_| {},
        &AtomicBool::new(false),
    );
    assert!(failed.is_err());
    assert!(own.root().join("mark").exists());

    bench.install().unwrap();
    assert!(!own.root().join("mark").exists());
    assert!(!own.installed().unwrap().outdated());
    assert!(bench.leftovers().is_empty());
}

#[test]
fn extensions_that_are_not_chosen_go_and_a_bad_one_does_not_come() {
    let bench = Bench::new();
    bench.install().unwrap();
    let own = bench.own();
    let docker = own
        .root()
        .join("collections/ansible_collections/community/docker");
    fs::create_dir_all(&docker).unwrap();
    own.record()
        .save_value(&Some(Installed {
            base: BASE_VERSION.into(),
            extensions: vec!["community.docker".into()],
        }))
        .unwrap();
    // The real catalog entry, but the download is junk.
    let result = bench.apply(
        "",
        &["community.docker", "ansible.mysql"],
        &|_| Ok(()),
        &mut |_| {},
        &AtomicBool::new(false),
    );
    assert!(result.is_err());
    assert_eq!(own.installed().unwrap().extensions, ["community.docker"]);
    assert!(docker.exists());

    bench.install().unwrap();
    assert!(own.installed().unwrap().extensions.is_empty());
    assert!(!docker.exists());
    // The one runs need is never taken away.
    assert!(
        own.root()
            .join("collections/ansible_collections/ansible/posix")
            .exists()
    );
}

#[test]
fn removing_leaves_nothing() {
    let bench = Bench::new();
    bench.install().unwrap();
    bench.own().remove().unwrap();
    assert!(bench.own().installed().is_none());
    assert!(!bench.own().root().exists());
    assert!(bench.leftovers().is_empty());
    bench.own().remove().unwrap();
}

#[test]
fn a_copy_without_its_python_or_record_does_not_count() {
    let bench = Bench::new();
    bench.install().unwrap();
    let own = bench.own();
    fs::remove_file(own.python()).unwrap();
    assert!(own.installed().is_none());
    bench.install().unwrap();
    fs::write(own.root().join("installed.json"), "damaged").unwrap();
    assert!(own.installed().is_none());
}

#[test]
fn verify_wants_the_exact_bytes() {
    let dir = tempfile::tempdir().unwrap();
    let piece = piece(dir.path(), "a", "f", Place::Root);
    assert_eq!(verify(piece, &dir.path().join("a")), Ok(()));
    fs::write(dir.path().join("b"), "x").unwrap();
    assert!(verify(piece, &dir.path().join("b")).is_err());
    assert!(verify(piece, &dir.path().join("missing")).is_err());
}
