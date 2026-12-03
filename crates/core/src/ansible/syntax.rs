//! `ansible-playbook --syntax-check`: what Ansible itself thinks of a
//! playbook's YAML and structure, before anything runs anywhere.
//!
//! Ansible fills in templates even for this check, so a playbook could run a
//! command here through a lookup. The check therefore runs in a macOS
//! sandbox: no network, no other programs, no writing outside its own
//! folder. Without the sandbox there is no check.

use super::process::{Ansible, Tool, WorkDir, command, tidy};
use std::{
    io::{self, Read},
    path::Path,
    process::{Child, Command, Stdio},
    time::{Duration, Instant},
};
use vantly_i18n::{Message, Text};

const LIMIT: Duration = Duration::from_secs(30);

const SANDBOX: &str = "/usr/bin/sandbox-exec";
/// Everything not named is refused. Reading is allowed: what is read can
/// only end up in the error shown to the user. The interpreter may start
/// (Python re-executes itself on macOS) and is confined like the rest.
const PROFILE: &str = r#"(version 1)
(deny default)
(allow process-fork)
(allow process-exec
  (literal (param "ANSIBLE"))
  (literal (param "REAL"))
  (literal "/usr/bin/env")
  (regex #"/[Pp]ython[0-9.]*$"))
(allow file-read*)
(allow file-write* (subpath (param "DIR")) (literal "/dev/null"))
(allow sysctl-read)
(allow signal (target self))
"#;

/// `ansible-playbook` inside the sandbox, with the environment of a run.
fn caged(ansible: &Ansible, dir: &Path) -> io::Result<Command> {
    // The sandbox compares real paths: `/var` is a link to `/private/var`.
    let dir = dir.canonicalize()?;
    let plain = command(ansible, Tool::Playbook, &dir, &dir);
    let program = Path::new(plain.get_program());
    let real = program.canonicalize()?;
    let mut caged = Command::new(SANDBOX);
    let define = |name: &str, path: &Path| {
        let mut value = std::ffi::OsString::from(format!("{name}="));
        value.push(path);
        value
    };
    caged
        .args(["-p", PROFILE])
        .arg("-D")
        .arg(define("ANSIBLE", program))
        .arg("-D")
        .arg(define("REAL", &real))
        .arg("-D")
        .arg(define("DIR", &dir))
        .arg(program)
        .args(plain.get_args())
        .current_dir(&dir)
        .env_clear()
        .envs(
            plain
                .get_envs()
                .filter_map(|(key, value)| Some((key, value?))),
        );
    // Its own group: a timeout ends everything it started.
    #[cfg(unix)]
    std::os::unix::process::CommandExt::process_group(&mut caged, 0);
    Ok(caged)
}

fn kill_group(child: &mut Child) {
    let _ = Command::new("/bin/kill")
        .args(["-KILL", "--", &format!("-{}", child.id())])
        .status();
    let _ = child.kill();
    let _ = child.wait();
}

/// `Err` carries Ansible's own explanation (with the line and column).
pub fn syntax_check(ansible: &Ansible, text: &str) -> Result<(), Message> {
    let failed = |reason: String| Message::from(Text::AnsibleStartFailed).with("reason", reason);
    let dir = WorkDir::new().map_err(|e| failed(e.to_string()))?;
    dir.write("playbook.yml", text.as_bytes())
        .and_then(|_| dir.write("ansible.cfg", b""))
        .map_err(|e| failed(e.to_string()))?;
    // Nothing connects anywhere: no control sockets are made.
    let mut child = caged(ansible, dir.path())
        .map_err(|e| failed(e.to_string()))?
        .args(["--syntax-check", "-i", "localhost,", "playbook.yml"])
        .env("ANSIBLE_STDOUT_CALLBACK", "default")
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| failed(e.to_string()))?;
    let started = Instant::now();
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break status,
            Ok(None) if started.elapsed() < LIMIT => std::thread::sleep(Duration::from_millis(50)),
            _ => {
                kill_group(&mut child);
                return Err(Message::from(Text::AnsibleSyntaxTimeout).with("secs", LIMIT.as_secs()));
            }
        }
    };
    if status.success() {
        return Ok(());
    }
    let mut errors = String::new();
    if let Some(mut stderr) = child.stderr.take() {
        let _ = stderr.read_to_string(&mut errors);
    }
    // Ansible names the folder by its real path.
    let real = dir.path().canonicalize().unwrap_or_default();
    Err(Message::raw(tidy(&tidy(errors.trim(), &real), dir.path())))
}

/// The line an Ansible error points at, from either form it uses:
/// `Origin: playbook.yml:4:4` (2.19 and later) or `line 4, column 4`.
pub fn error_line(text: &str) -> Option<usize> {
    let number = |rest: &str| -> Option<usize> {
        let digits: String = rest.chars().take_while(char::is_ascii_digit).collect();
        digits.parse().ok().filter(|n| *n > 0)
    };
    if let Some(at) = text.find("playbook.yml:") {
        return number(&text[at + "playbook.yml:".len()..]);
    }
    let at = text.find("line ")?;
    number(&text[at + "line ".len()..])
}

#[cfg(test)]
#[path = "tests/syntax.rs"]
mod tests;
