//! `ansible-playbook --syntax-check`: what Ansible itself thinks of a
//! playbook's YAML and structure, before anything runs anywhere.

use super::process::{WorkDir, command, tidy};
use std::{
    io::Read,
    path::Path,
    process::Stdio,
    time::{Duration, Instant},
};
use vantly_i18n::{Message, Text};

const LIMIT: Duration = Duration::from_secs(30);

/// `Err` carries Ansible's own explanation (with the line and column).
pub fn syntax_check(ansible: &Path, text: &str) -> Result<(), Message> {
    let failed = |reason: String| Message::from(Text::AnsibleStartFailed).with("reason", reason);
    let dir = WorkDir::new().map_err(|e| failed(e.to_string()))?;
    dir.write("playbook.yml", text.as_bytes())
        .and_then(|_| dir.write("ansible.cfg", b""))
        .map_err(|e| failed(e.to_string()))?;
    // Nothing connects anywhere: no control sockets are made.
    let mut child = command(ansible, dir.path(), dir.path())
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
                let _ = child.kill();
                let _ = child.wait();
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
    Err(Message::raw(tidy(errors.trim(), dir.path())))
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
