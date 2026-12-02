//! The files a run hands to Ansible: the inventory, an ssh config and a
//! `known_hosts`. Ansible connects to each server by an alias; the ssh
//! config says where the alias leads, which key to offer (one, through the
//! agent) and that the host key must be exactly the one Vantly checked.
//! Nothing from the user's own `~/.ssh` is read.

use crate::servers::Server;
use std::{fmt::Write, path::Path};

/// One server of a run, ready for the files.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Target {
    /// The name Ansible shows: from the server's name, made safe.
    pub alias: String,
    pub server: Server,
    /// The user key to offer, `ssh-ed25519 AAAA…`.
    pub user_key: String,
    /// The host key that matched the pin, `ssh-ed25519 AAAA…`.
    pub host_key: String,
}

/// Aliases from server names: letters, digits, `-`, `_`, `.` kept,
/// anything else becomes `_`; repeats get `_2`, `_3`…
pub fn aliases(servers: &[Server]) -> Vec<String> {
    let mut taken: Vec<String> = Vec::new();
    for server in servers {
        let base: String = server
            .name
            .chars()
            .map(|c| {
                if c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.') {
                    c
                } else {
                    '_'
                }
            })
            .collect();
        let base = base.trim_matches(|c| c == '_' || c == '.' || c == '-');
        let base = if base.is_empty() { "host" } else { base };
        let mut alias = base.to_owned();
        let mut n = 2;
        while taken.contains(&alias) {
            alias = format!("{base}_{n}");
            n += 1;
        }
        taken.push(alias);
    }
    taken
}

/// INI inventory: every alias under `all`, then a section per group.
pub fn inventory(targets: &[Target]) -> String {
    let mut out = String::from("[all]\n");
    for target in targets {
        let _ = writeln!(out, "{}", target.alias);
    }
    let mut groups: Vec<&str> = targets
        .iter()
        .flat_map(|t| t.server.groups.iter().map(String::as_str))
        .collect();
    groups.sort_unstable();
    groups.dedup();
    for group in groups {
        let _ = writeln!(out, "\n[{group}]");
        for target in targets
            .iter()
            .filter(|t| t.server.groups.iter().any(|g| g == group))
        {
            let _ = writeln!(out, "{}", target.alias);
        }
    }
    out
}

/// The key file name for a target: ssh offers exactly this key.
pub fn key_file(target: &Target) -> String {
    format!("{}.pub", target.alias)
}

fn host_name(server: &Server) -> &str {
    server
        .host
        .strip_prefix('[')
        .and_then(|h| h.strip_suffix(']'))
        .unwrap_or(&server.host)
}

/// `-F` config for ssh. Host keys are looked up by alias (`HostKeyAlias`),
/// so ports and IPv6 addresses need no special `known_hosts` syntax.
pub fn ssh_config(targets: &[Target], dir: &Path) -> String {
    let dir = dir.display();
    let mut out = String::new();
    for target in targets {
        let server = &target.server;
        let _ = write!(
            out,
            "Host {alias}\n  HostName {host}\n  Port {port}\n  User {user}\n  HostKeyAlias {alias}\n  IdentityFile \"{dir}/keys/{file}\"\n\n",
            alias = target.alias,
            host = host_name(server),
            port = server.port,
            user = server.user,
            file = key_file(target),
        );
    }
    let _ = write!(
        out,
        "Host *\n  IdentitiesOnly yes\n  PubkeyAuthentication yes\n  PasswordAuthentication no\n  KbdInteractiveAuthentication no\n  StrictHostKeyChecking yes\n  UserKnownHostsFile \"{dir}/known_hosts\"\n  GlobalKnownHostsFile /dev/null\n  UpdateHostKeys no\n  ConnectTimeout 10\n  ServerAliveInterval 15\n"
    );
    out
}

pub fn known_hosts(targets: &[Target]) -> String {
    let mut out = String::new();
    for target in targets {
        let _ = writeln!(out, "{} {}", target.alias, target.host_key);
    }
    out
}
