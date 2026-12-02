//! Which servers a playbook is for, from the `hosts:` of its plays, to
//! check them in advance. Only a suggestion: the user picks before a run,
//! and the inventory holds just the picked servers.

use super::inventory::aliases;
use crate::servers::Server;

/// The `hosts:` patterns of the plays: `all`, groups, names. Exclusions
/// (`!db`) and intersections (`&web`) are left to Ansible.
pub fn host_patterns(text: &str) -> Vec<String> {
    let mut patterns = Vec::new();
    for line in text.lines() {
        let indent = line.len() - line.trim_start().len();
        let trimmed = line.trim_start().trim_start_matches("- ").trim_start();
        // Plays are top level: `- hosts:` or `  hosts:` under `- name:`.
        if indent > 2 {
            continue;
        }
        let Some(value) = trimmed.strip_prefix("hosts:") else {
            continue;
        };
        let value = value.split(" #").next().unwrap_or_default();
        let value = value.trim().trim_matches(|c| c == '"' || c == '\'');
        for pattern in value.split([',', ':']).map(str::trim) {
            if !pattern.is_empty()
                && !pattern.starts_with(['!', '&'])
                && !patterns.iter().any(|p| p == pattern)
            {
                patterns.push(pattern.to_owned());
            }
        }
    }
    patterns
}

/// Servers the patterns name: everything for `all` or `*`, members of a
/// named group, a server by its name or its Ansible alias.
pub fn preselect(text: &str, servers: &[Server]) -> Vec<String> {
    let patterns = host_patterns(text);
    let names = aliases(servers);
    servers
        .iter()
        .zip(names)
        .filter(|(server, alias)| {
            patterns.iter().any(|p| {
                p == "all"
                    || p == "*"
                    || server.groups.iter().any(|g| g == p)
                    || server.name == *p
                    || alias == p
            })
        })
        .map(|(server, _)| server.id.clone())
        .collect()
}
