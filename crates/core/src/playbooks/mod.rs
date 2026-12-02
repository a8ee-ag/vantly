//! Ansible playbooks kept inside Vantly: sealed like the server list, with
//! import from `.yml` files or a folder and export back to
//! files. Running them lives elsewhere.
//! Everything public is listed here; the files are private.

mod files;
mod model;
mod store;

pub use files::{export_all, export_one, import_dir, import_file};
pub use model::{
    MAX_NAME, MAX_TEXT, Playbook, PlaybookError, check_name, check_playbooks, check_text,
    unique_name,
};
pub use store::{PlaybookStore, playbooks_file};

#[cfg(test)]
#[path = "tests/playbooks.rs"]
mod tests;
