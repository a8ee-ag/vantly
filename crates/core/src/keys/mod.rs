//! The SSH key library: the list of keys on disk. Private keys live in
//! `vantly-secrets`.

mod library;

pub use library::{
    KeyEntry, KeyLibrary, LibraryError, Origin, forget_lost, has_saved_keys, library_file,
};

#[cfg(test)]
#[path = "tests/keys.rs"]
mod tests;
