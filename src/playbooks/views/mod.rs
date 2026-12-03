//! The "Playbooks" section: the list with import and export, and the
//! editor. Everything public is listed here; the files are private.

mod blocked;
mod detail;
mod editor;
mod files;
mod hints;
mod install;
mod launch;
mod list;
mod page;
mod run;
mod script;
mod table;

pub use install::InstallDialog;
pub use page::PlaybooksPage;

/// What a new playbook starts with: a play that only reads, ready to run.
const NEW_PLAYBOOK: &str = "\
# To ask for a secret before each run, add a line like this one, without
# the leading `# `:   # vantly: secret root_password Root password
- name: New playbook
  hosts: all
  gather_facts: false
  tasks:
    - name: Uptime
      ansible.builtin.raw: uptime
";
