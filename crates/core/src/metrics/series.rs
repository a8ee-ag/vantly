//! Turns raw counters into rates and keeps a short history for charts.

use super::reading::{Disk, Memory, Reading, Traffic, percent};
use std::{collections::VecDeque, time::Duration};

/// What the screens show at one moment.
#[derive(Clone, Debug, PartialEq)]
pub struct Sample {
    /// `None` on the first reading: a rate needs two of them.
    pub cpu_percent: Option<f32>,
    pub cpus: u32,
    pub memory: Memory,
    pub load: [f32; 3],
    pub uptime_secs: u64,
    pub rx_per_sec: Option<f64>,
    pub tx_per_sec: Option<f64>,
    pub disks: Vec<Disk>,
}

impl Sample {
    pub fn memory_percent(&self) -> f32 {
        let used = self
            .memory
            .total_kb
            .saturating_sub(self.memory.available_kb);
        percent(used, self.memory.total_kb)
    }

    pub fn swap_percent(&self) -> f32 {
        let used = self
            .memory
            .swap_total_kb
            .saturating_sub(self.memory.swap_free_kb);
        percent(used, self.memory.swap_total_kb)
    }

    /// The fullest disk: that is the one worth noticing in the list.
    pub fn fullest_disk(&self) -> Option<&Disk> {
        self.disks
            .iter()
            .max_by(|a, b| a.percent().total_cmp(&b.percent()))
    }
}

/// Remembers the previous reading to compute CPU load and traffic rates.
#[derive(Default)]
pub struct Tracker {
    previous: Option<Reading>,
}

impl Tracker {
    /// `elapsed` is the time since the previous reading.
    pub fn next(&mut self, reading: Reading, elapsed: Duration) -> Sample {
        let previous = self.previous.replace(reading.clone());
        let mut cpu_percent = None;
        let mut rx_per_sec = None;
        let mut tx_per_sec = None;
        if let Some(previous) = previous {
            let busy = reading.cpu.busy.checked_sub(previous.cpu.busy);
            let idle = reading.cpu.idle.checked_sub(previous.cpu.idle);
            // A counter that went back means a reboot: skip one rate.
            if let (Some(busy), Some(idle)) = (busy, idle)
                && let Some(total) = busy.checked_add(idle)
                && total > 0
            {
                cpu_percent = Some(percent(busy, total));
            }
            let secs = elapsed.as_secs_f64();
            if secs > 0.0
                && let Some((rx, tx)) = traffic_delta(&previous.interfaces, &reading.interfaces)
            {
                rx_per_sec = Some(rx as f64 / secs);
                tx_per_sec = Some(tx as f64 / secs);
            }
        }
        Sample {
            cpu_percent,
            cpus: reading.cpus,
            memory: reading.memory,
            load: reading.load,
            uptime_secs: reading.uptime_secs,
            rx_per_sec,
            tx_per_sec,
            disks: reading.disks,
        }
    }
}

/// Bytes moved since the previous reading, over interfaces present in both:
/// a new interface brings its whole lifetime counter, not traffic. `None`
/// when a counter went back (reboot, driver reload) or every interface is new.
fn traffic_delta(before: &[Traffic], now: &[Traffic]) -> Option<(u64, u64)> {
    let mut common = false;
    let (mut rx, mut tx) = (0u64, 0u64);
    for current in now {
        let Some(old) = before.iter().find(|i| i.name == current.name) else {
            continue;
        };
        common = true;
        rx = rx.saturating_add(current.rx_bytes.checked_sub(old.rx_bytes)?);
        tx = tx.saturating_add(current.tx_bytes.checked_sub(old.tx_bytes)?);
    }
    (common || now.is_empty()).then_some((rx, tx))
}

/// The last `capacity` samples, oldest first.
#[derive(Clone, Debug, PartialEq)]
pub struct History {
    samples: VecDeque<Sample>,
    capacity: usize,
}

impl History {
    pub fn new(capacity: usize) -> Self {
        Self {
            samples: VecDeque::with_capacity(capacity),
            capacity: capacity.max(1),
        }
    }

    pub fn push(&mut self, sample: Sample) {
        if self.samples.len() == self.capacity {
            self.samples.pop_front();
        }
        self.samples.push_back(sample);
    }

    pub fn latest(&self) -> Option<&Sample> {
        self.samples.back()
    }

    pub fn capacity(&self) -> usize {
        self.capacity
    }

    /// One value per sample; gaps (no rate yet) stay `None`.
    pub fn series(&self, value: impl Fn(&Sample) -> Option<f64>) -> Vec<Option<f64>> {
        self.samples.iter().map(value).collect()
    }
}
