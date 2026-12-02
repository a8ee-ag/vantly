//! Playbooks to and from `.yml` files. Imported text is checked like typed
//! text; exported files never replace a file that is already there, and are
//! readable by the user only.

use super::{MAX_TEXT, PlaybookError, check_name, check_text};
use crate::playbooks::Playbook;
use std::{
    fs,
    io::{self, Read, Write},
    os::unix::fs::OpenOptionsExt,
    path::{Path, PathBuf},
};

/// Files taken from one folder: a dozen is normal; thousands is a mistake.
const MAX_FILES: usize = 200;

fn io_error(error: io::Error) -> PlaybookError {
    PlaybookError::Io(error.to_string())
}

fn is_playbook(path: &Path) -> bool {
    let hidden = path
        .file_name()
        .and_then(|n| n.to_str())
        .is_none_or(|n| n.starts_with('.'));
    let yaml = path
        .extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| e.eq_ignore_ascii_case("yml") || e.eq_ignore_ascii_case("yaml"));
    !hidden && yaml && path.is_file()
}

/// `(name, text)` from one file; the name is the file name without `.yml`.
pub fn import_file(path: &Path) -> Result<(String, String), PlaybookError> {
    let file = fs::File::open(path).map_err(io_error)?;
    // One byte past the limit is enough to know it is too large.
    let mut raw = Vec::new();
    file.take(MAX_TEXT as u64 + 1)
        .read_to_end(&mut raw)
        .map_err(io_error)?;
    if raw.len() > MAX_TEXT {
        return Err(PlaybookError::TooLarge);
    }
    let text = String::from_utf8(raw).map_err(|_| PlaybookError::NotText)?;
    check_text(&text)?;
    let stem = path
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_default();
    Ok((check_name(&stem)?, text))
}

/// Every `.yml`/`.yaml` file directly in `dir`, by name: the playbooks that
/// read well and, apart, the files that did not with why.
#[allow(clippy::type_complexity)]
pub fn import_dir(
    dir: &Path,
) -> Result<(Vec<(String, String)>, Vec<(String, PlaybookError)>), PlaybookError> {
    let mut paths: Vec<PathBuf> = fs::read_dir(dir)
        .map_err(io_error)?
        .filter_map(|entry| entry.ok().map(|e| e.path()))
        .filter(|path| is_playbook(path))
        .collect();
    paths.sort();
    paths.truncate(MAX_FILES);
    let (mut good, mut bad) = (Vec::new(), Vec::new());
    for path in paths {
        let file = path
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        match import_file(&path) {
            Ok(playbook) => good.push(playbook),
            Err(error) => bad.push((file, error)),
        }
    }
    Ok((good, bad))
}

/// A file name from a playbook name: letters, digits, `-`, `_`, `.` kept,
/// anything else (`/`, spaces, Cyrillic) becomes `-`.
fn file_stem(name: &str) -> String {
    let stem: String = name
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.') {
                c
            } else {
                '-'
            }
        })
        .collect();
    let stem = stem.trim_matches(|c| c == '-' || c == '.');
    if stem.is_empty() {
        "playbook".to_owned()
    } else {
        stem.to_owned()
    }
}

/// Writes a new file; an existing one is left alone (`AlreadyExists`).
fn write_new(path: &Path, text: &str) -> io::Result<()> {
    let mut file = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(path)?;
    file.write_all(text.as_bytes())
}

/// Writes to exactly `path` (a save dialog already asked about replacing).
pub fn export_one(playbook: &Playbook, path: &Path) -> Result<(), PlaybookError> {
    let mut file = fs::OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(true)
        .mode(0o600)
        .open(path)
        .map_err(io_error)?;
    file.write_all(playbook.text.as_bytes()).map_err(io_error)
}

/// One `.yml` per playbook in `dir`; a taken name gets `-2`, `-3`… Returns
/// the files written.
pub fn export_all(list: &[Playbook], dir: &Path) -> Result<Vec<PathBuf>, PlaybookError> {
    let mut written = Vec::new();
    for playbook in list {
        let stem = file_stem(&playbook.name);
        let mut n = 1;
        loop {
            let name = if n == 1 {
                format!("{stem}.yml")
            } else {
                format!("{stem}-{n}.yml")
            };
            let path = dir.join(name);
            match write_new(&path, &playbook.text) {
                Ok(()) => {
                    written.push(path);
                    break;
                }
                Err(error) if error.kind() == io::ErrorKind::AlreadyExists && n < 1000 => n += 1,
                Err(error) => return Err(io_error(error)),
            }
        }
    }
    Ok(written)
}
