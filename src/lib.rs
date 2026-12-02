//! Vantly: a native server manager. Feature modules hold their own logic and
//! views; only `desktop` knows about macOS windows, so the core can later run
//! inside an iOS shell unchanged.
//!
//! No `unsafe` here: operating-system calls live in the `vantly-platform` crate.

#![forbid(unsafe_code)]

pub mod desktop;
pub mod docker;
pub mod forwarding;
pub mod i18n;
pub mod keys;
pub mod listener;
pub mod metrics;
pub mod overview;
pub mod playbooks;
pub mod servers;
pub mod session;
pub mod settings;
pub mod ssh;
pub mod terminal;

pub use vantly_core::storage;
