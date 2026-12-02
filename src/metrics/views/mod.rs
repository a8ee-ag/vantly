//! Metrics on screen: a compact strip in the server list and the server page.
//! Everything public is listed here; the files are private.

mod detail;
mod strip;

pub use detail::ServerDetail;
pub use strip::MetricsStrip;
