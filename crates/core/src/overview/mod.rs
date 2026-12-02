//! The overview's logic: counts, "Needs attention" and the pixel pictures'
//! numbers. Drawing lives in the app.

mod attention;
pub mod pixel;

pub use attention::{Counts, Issue, Severity, counts, issues};

#[cfg(test)]
#[path = "tests/overview.rs"]
mod tests;
