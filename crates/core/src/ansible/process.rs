//! Finding and starting `ansible-playbook`: where it is installed, a private
//! working folder per run, and an environment that ignores whatever the
//! user's shell or `ansible.cfg` would add.

use super::{
    own::{COLLECTIONS, OwnAnsible},
    ready::CALLBACK,
};
use std::{
    fs,
    io::{self, Write},
    os::unix::fs::{DirBuilderExt, OpenOptionsExt, PermissionsExt},
    path::{Path, PathBuf},
    process::Command,
};

/// An app started from the Finder does not get the shell's `PATH`: the
/// usual install places come first.
const PLACES: [&str; 3] = ["/opt/homebrew/bin", "/usr/local/bin", "/usr/bin"];

fn executable(path: &Path) -> bool {
    fs::metadata(path).is_ok_and(|m| m.is_file() && m.permissions().mode() & 0o111 != 0)
}

/// The Ansible to use: Vantly's own copy, or the system's `ansible-playbook`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Ansible {
    Own(OwnAnsible),
    System(PathBuf),
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Tool {
    Playbook,
    Doc,
}

/// Vantly's own copy first: it is installed only when the user asks for it.
pub fn find_ansible() -> Option<Ansible> {
    let own = OwnAnsible::default_location().filter(|own| own.installed().is_some());
    own.map(Ansible::Own)
        .or_else(|| find_system().map(Ansible::System))
}

fn find_system() -> Option<PathBuf> {
    let home = std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".local/bin"));
    let path = std::env::var_os("PATH").unwrap_or_default();
    PLACES
        .iter()
        .map(PathBuf::from)
        .chain(home)
        .chain(std::env::split_paths(&path))
        // An empty or relative entry would mean the folder Vantly started in.
        .filter(|dir| dir.is_absolute())
        .map(|dir| dir.join("ansible-playbook"))
        .find(|candidate| executable(candidate))
}

/// A fresh folder only the user can enter; removed with the value.
pub(super) struct WorkDir(PathBuf);

impl WorkDir {
    /// In the user's temp folder (on macOS private to the user).
    pub fn new() -> io::Result<Self> {
        Self::create(&std::env::temp_dir(), "vantly-run-")
    }

    /// Under `/tmp`, for ssh's control sockets: a Unix socket path may not be
    /// longer than 104 bytes, and the macOS temp folder alone takes about 50.
    /// The folder is still `0700` and has a random name.
    pub fn short() -> io::Result<Self> {
        Self::create(Path::new("/tmp"), "vantly-")
    }

    fn create(base: &Path, prefix: &str) -> io::Result<Self> {
        let mut random = [0u8; 8];
        getrandom::fill(&mut random).map_err(|e| io::Error::other(e.to_string()))?;
        let name: String = random.iter().map(|b| format!("{b:02x}")).collect();
        let dir = base.join(format!("{prefix}{name}"));
        // `create` fails on anything already there, a planted link included.
        fs::DirBuilder::new().mode(0o700).create(&dir)?;
        Ok(Self(dir))
    }

    pub fn path(&self) -> &Path {
        &self.0
    }

    /// A file readable by the user only.
    pub fn write(&self, name: &str, bytes: &[u8]) -> io::Result<PathBuf> {
        let path = self.0.join(name);
        if let Some(parent) = path.parent() {
            fs::DirBuilder::new()
                .recursive(true)
                .mode(0o700)
                .create(parent)?;
        }
        let mut file = fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(0o600)
            .open(&path)?;
        file.write_all(bytes)?;
        Ok(path)
    }
}

impl Drop for WorkDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// `ansible-playbook` or `ansible-doc` with a clean environment: only what it
/// needs, plus the settings that make a run predictable — no retry files, no
/// colours, JSON events on stdout, our ssh config and control sockets in the
/// folder.
pub(super) fn command(ansible: &Ansible, tool: Tool, dir: &Path, sockets: &Path) -> Command {
    let mut command = match ansible {
        Ansible::Own(own) => {
            // `-I`: only this copy's packages, none from the user's folders.
            // It also ignores `PYTHONWARNINGS`, so that comes as `-W`.
            let mut command = Command::new(own.python());
            command
                .args(["-I", "-W", "ignore", "-m", "ansible"])
                .arg(match tool {
                    Tool::Playbook => "playbook",
                    Tool::Doc => "doc",
                });
            command
        }
        Ansible::System(playbook) => Command::new(match tool {
            Tool::Playbook => playbook.clone(),
            // It sits next to `ansible-playbook`.
            Tool::Doc => playbook.with_file_name("ansible-doc"),
        }),
    };
    let bin = Path::new(command.get_program())
        .parent()
        .map(Path::to_path_buf)
        .unwrap_or_default();
    let path = std::env::join_paths([bin, "/usr/bin".into(), "/bin".into(), "/usr/sbin".into()])
        .unwrap_or_default();
    command.current_dir(dir).env_clear().env("PATH", path);
    if let Ansible::Own(own) = ansible {
        command.env("ANSIBLE_COLLECTIONS_PATH", own.root().join(COLLECTIONS));
    }
    for kept in ["HOME", "USER", "LOGNAME", "TMPDIR"] {
        if let Some(value) = std::env::var_os(kept) {
            command.env(kept, value);
        }
    }
    let dir = dir.display();
    command
        .env("LANG", "en_US.UTF-8")
        // Python libraries' notes to developers; Ansible's own warnings stay.
        .env("PYTHONWARNINGS", "ignore")
        .env("ANSIBLE_CONFIG", format!("{dir}/ansible.cfg"))
        .env("ANSIBLE_STDOUT_CALLBACK", CALLBACK)
        .env("ANSIBLE_NOCOLOR", "True")
        .env("ANSIBLE_RETRY_FILES_ENABLED", "False")
        .env("ANSIBLE_HOST_KEY_CHECKING", "True")
        .env("ANSIBLE_PIPELINING", "True")
        .env(
            "ANSIBLE_SSH_ARGS",
            format!("-F {dir}/ssh_config -o ControlMaster=auto -o ControlPersist=30s"),
        )
        .env("ANSIBLE_SSH_CONTROL_PATH_DIR", sockets)
        .env("ANSIBLE_LOCAL_TEMP", format!("{dir}/tmp"))
        .env("ANSIBLE_SSH_RETRIES", "0");
    command
}

/// The folder's path taken out of Ansible's messages: `playbook.yml` reads
/// better than `/var/folders/…/vantly-run-…/playbook.yml`.
pub(super) fn tidy(text: &str, dir: &Path) -> String {
    text.replace(&format!("{}/", dir.display()), "")
}
