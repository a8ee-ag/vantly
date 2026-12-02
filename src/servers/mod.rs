//! Server screens and the fleet of monitors. The model and the list on disk
//! live in `vantly-core`.

pub mod fleet;
pub mod views;

pub use vantly_core::servers::*;

#[cfg(test)]
#[path = "tests/search.rs"]
mod tests;
