//! Installing and changing the copy, on its own thread. A new copy is made
//! aside, tried, and only then put in place; a failure or a cancel leaves
//! what was there before.

use super::{
    COLLECTIONS, Installed, OwnAnsible, SITE,
    catalog::{EXTENSIONS, Piece, Place, extension_pieces},
    fetch::{Curl, Fetch, verify},
    pieces::{BASE, BASE_VERSION},
};
use crate::ansible::{Ansible, Readiness, ready::readiness_of};
use std::{
    fs, io,
    path::{Path, PathBuf},
    process::{Command, Stdio},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
};
use tokio::sync::mpsc;
use vantly_i18n::{Message, Text};
use vantly_platform::private;

const TAR: &str = "/usr/bin/tar";
/// Folders being made or thrown away, next to the copy.
const ASIDE: &str = ".ansible-";

#[derive(Clone, Debug, PartialEq)]
pub enum Progress {
    Downloading {
        name: &'static str,
        done: u64,
        total: u64,
    },
    Unpacking(&'static str),
    /// Starting the new Ansible once.
    Trying,
    Finished(Result<(), Message>),
}

pub type Updates = mpsc::UnboundedReceiver<Progress>;

/// One installation; dropping it cancels.
pub struct Install(Arc<AtomicBool>);

impl Install {
    /// Makes the copy have exactly the `chosen` extensions.
    pub fn start(own: OwnAnsible, chosen: Vec<String>) -> (Self, Updates) {
        let (sender, updates) = mpsc::unbounded_channel();
        let cancelled = Arc::new(AtomicBool::new(false));
        let (stop, fallback) = (cancelled.clone(), sender.clone());
        let started = std::thread::Builder::new()
            .name("ansible-install".into())
            .spawn(move || {
                let mut work = Work {
                    fetch: &Curl,
                    base: &BASE,
                    attempt: &attempt,
                    report: &mut |progress| {
                        let _ = sender.send(progress);
                    },
                    cancelled: &stop,
                };
                let result = work.apply(&own, &chosen);
                let _ = sender.send(Progress::Finished(result));
            });
        if let Err(error) = started {
            let _ = fallback.send(Progress::Finished(Err(folder_failed(error))));
        }
        (Self(cancelled), updates)
    }

    pub fn cancel(&self) {
        self.0.store(true, Ordering::SeqCst);
    }
}

impl Drop for Install {
    fn drop(&mut self) {
        self.cancel();
    }
}

fn folder_failed(error: io::Error) -> Message {
    Message::from(Text::InstallFolderFailed).with("reason", error.to_string())
}

fn attempt(own: &OwnAnsible) -> Result<(), Message> {
    let failed = |reason: Message| Message::from(Text::InstallNotWorking).with("reason", reason);
    match readiness_of(&Ansible::Own(own.clone())) {
        Readiness::Ready => Ok(()),
        Readiness::Broken(why) => Err(failed(why)),
        Readiness::Incomplete | Readiness::Missing | Readiness::Unsupported => {
            Err(failed(Text::BlockedIncomplete.into()))
        }
    }
}

/// A new name next to `root`, not taken yet.
pub(super) fn sibling(root: &Path) -> io::Result<PathBuf> {
    let mut random = [0u8; 8];
    getrandom::fill(&mut random).map_err(|e| io::Error::other(e.to_string()))?;
    let name: String = random.iter().map(|b| format!("{b:02x}")).collect();
    Ok(root.with_file_name(format!("{ASIDE}{name}")))
}

/// A private folder next to the copy (same disk, so it can be renamed into
/// place); deleted with the value.
struct Staging(PathBuf);

impl Staging {
    fn new(root: &Path) -> io::Result<Self> {
        if let Some(parent) = root.parent() {
            fs::create_dir_all(parent)?;
        }
        let path = sibling(root)?;
        private::create_dir(&path)?;
        Ok(Self(path))
    }
}

impl Drop for Staging {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// What a crash left behind.
fn sweep(root: &Path) {
    let Some(entries) = root.parent().and_then(|dir| fs::read_dir(dir).ok()) else {
        return;
    };
    for entry in entries.flatten() {
        let ours = entry.file_name().to_string_lossy().starts_with(ASIDE);
        if ours && entry.file_type().is_ok_and(|kind| kind.is_dir()) {
            let _ = fs::remove_dir_all(entry.path());
        }
    }
}

fn unpack(piece: &Piece, archive: &Path, root: &Path) -> Result<(), Message> {
    let failed = |reason: String| {
        Message::from(Text::InstallUnpackFailed)
            .with("name", piece.name)
            .with("reason", reason)
    };
    let dest = folder(piece.place, root);
    fs::create_dir_all(&dest).map_err(folder_failed)?;
    // `tar` here reads wheels (zip) as well as `.tar.gz`.
    let output = Command::new(TAR)
        .arg("-xof")
        .arg(archive)
        .arg("-C")
        .arg(&dest)
        .env_clear()
        .env("LANG", "en_US.UTF-8")
        .stdin(Stdio::null())
        .output()
        .map_err(|e| failed(e.to_string()))?;
    if output.status.success() {
        return Ok(());
    }
    let reason: String = String::from_utf8_lossy(&output.stderr)
        .trim()
        .chars()
        .take(500)
        .collect();
    Err(failed(reason))
}

fn folder(place: Place, root: &Path) -> PathBuf {
    match place {
        Place::Root => root.to_path_buf(),
        Place::Site => root.join(SITE),
        Place::Collection(namespace, name) => root
            .join(COLLECTIONS)
            .join("ansible_collections")
            .join(namespace)
            .join(name),
    }
}

pub(super) struct Work<'a> {
    pub fetch: &'a dyn Fetch,
    pub base: &'a [&'static Piece],
    /// Whether the new copy works.
    pub attempt: &'a dyn Fn(&OwnAnsible) -> Result<(), Message>,
    pub report: &'a mut dyn FnMut(Progress),
    pub cancelled: &'a AtomicBool,
}

impl Work<'_> {
    pub fn apply(&mut self, own: &OwnAnsible, chosen: &[String]) -> Result<(), Message> {
        sweep(own.root());
        let wanted = extension_pieces(chosen);
        let record = Installed {
            base: BASE_VERSION.to_owned(),
            extensions: EXTENSIONS
                .iter()
                .filter(|e| chosen.iter().any(|c| c == e.id))
                .map(|e| e.id.to_owned())
                .collect(),
        };
        match own.installed() {
            Some(now) if !now.outdated() => self.change(own, &wanted, record),
            _ => self.renew(own, &wanted, record),
        }
    }

    /// A whole new copy.
    fn renew(
        &mut self,
        own: &OwnAnsible,
        wanted: &[&'static Piece],
        record: Installed,
    ) -> Result<(), Message> {
        let staging = Staging::new(own.root()).map_err(folder_failed)?;
        let fresh = OwnAnsible::at(staging.0.join("new"));
        let pieces: Vec<&'static Piece> = self.base.iter().chain(wanted).copied().collect();
        self.bring(&pieces, &staging.0, fresh.root())?;
        (self.report)(Progress::Trying);
        (self.attempt)(&fresh)?;
        self.go_on()?;
        fresh
            .record()
            .save_value(&Some(record))
            .map_err(Message::from)?;
        let old = staging.0.join("old");
        let had_one = own.root().exists();
        if had_one {
            fs::rename(own.root(), &old).map_err(folder_failed)?;
        }
        fs::rename(fresh.root(), own.root()).map_err(|error| {
            if had_one {
                let _ = fs::rename(&old, own.root());
            }
            folder_failed(error)
        })
    }

    /// The same Ansible with other extensions.
    fn change(
        &mut self,
        own: &OwnAnsible,
        wanted: &[&'static Piece],
        record: Installed,
    ) -> Result<(), Message> {
        let place = |piece: &Piece| folder(piece.place, own.root());
        let missing: Vec<&'static Piece> = wanted
            .iter()
            .copied()
            .filter(|piece| !place(piece).exists())
            .collect();
        let staging = Staging::new(own.root()).map_err(folder_failed)?;
        let fresh = staging.0.join("new");
        self.bring(&missing, &staging.0, &fresh)?;
        self.go_on()?;
        for piece in &missing {
            let to = place(piece);
            if let Some(parent) = to.parent() {
                fs::create_dir_all(parent).map_err(folder_failed)?;
            }
            fs::rename(folder(piece.place, &fresh), to).map_err(folder_failed)?;
        }
        own.record()
            .save_value(&Some(record))
            .map_err(Message::from)?;
        let all: Vec<String> = EXTENSIONS.iter().map(|e| e.id.to_owned()).collect();
        for piece in extension_pieces(&all) {
            if !wanted.contains(&piece) && place(piece).exists() {
                fs::remove_dir_all(place(piece)).map_err(folder_failed)?;
            }
        }
        Ok(())
    }

    fn go_on(&self) -> Result<(), Message> {
        if self.cancelled.load(Ordering::SeqCst) {
            return Err(Text::InstallCancelled.into());
        }
        Ok(())
    }

    /// Downloads, checks and unpacks: all are checked before any is unpacked.
    fn bring(
        &mut self,
        pieces: &[&'static Piece],
        staging: &Path,
        root: &Path,
    ) -> Result<(), Message> {
        let total = pieces.iter().map(|piece| piece.size).sum();
        let mut before = 0;
        let file = |index: usize| staging.join(format!("{index}.download"));
        for (index, piece) in pieces.iter().enumerate() {
            let (report, cancelled) = (&mut *self.report, self.cancelled);
            self.fetch.fetch(piece, &file(index), &mut |arrived| {
                report(Progress::Downloading {
                    name: piece.name,
                    done: before + arrived,
                    total,
                });
                !cancelled.load(Ordering::SeqCst)
            })?;
            verify(piece, &file(index))?;
            before += piece.size;
        }
        for (index, piece) in pieces.iter().enumerate() {
            self.go_on()?;
            (self.report)(Progress::Unpacking(piece.name));
            unpack(piece, &file(index), root)?;
            fs::remove_file(file(index)).map_err(folder_failed)?;
        }
        Ok(())
    }
}
