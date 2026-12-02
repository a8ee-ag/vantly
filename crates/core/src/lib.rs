//! Vantly without a screen. No Dioxus and no `unsafe`: the app's screens and
//! the macOS services live elsewhere, so this can later run under iOS.
//!
//! Each domain's `mod.rs` lists what it offers; its files stay private.

#![forbid(unsafe_code)]

pub mod ansible;
pub mod docker;
pub mod forwarding;
pub mod keys;
pub mod listener;
pub mod metrics;
pub mod overview;
pub mod playbooks;
pub mod servers;
pub mod ssh;
pub mod storage;
pub mod terminal;
