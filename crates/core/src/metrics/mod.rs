//! Live metrics without an agent: `/proc` and `df` read over SSH every few
//! seconds. History lives in memory while the app is open.

pub mod chart;
pub mod format;
mod monitor;
mod reading;
mod series;
mod status;

pub use monitor::{DEFAULT_INTERVAL, DOCKER_EVERY, KeySource, Monitor, RETRY, Report, Update};
pub use reading::{COMMAND, CpuTimes, Disk, Memory, Reading, ReadingError, Traffic, parse};
pub use series::{History, Sample, Tracker};
pub use status::{HISTORY, ServerMetrics, Status, history_len};

#[cfg(test)]
#[path = "tests/metrics.rs"]
mod tests;
