//! Numbers behind the overview pictures: what colour a lamp is, how many
//! cells a bar lights, what a building looks like. No drawing here.

use super::{Issue, Severity};
use crate::{
    metrics::{History, ServerMetrics, Status, format::Level},
    servers::Server,
};
use vantly_i18n::{Message, Text};

/// One server as the pictures see it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Light {
    Ok,
    Warn,
    Crit,
    /// Watched, but not answering.
    Offline,
    /// Not watched yet: no key, connecting, locked.
    Idle,
}

impl Light {
    pub fn class(self) -> &'static str {
        match self {
            Self::Ok => "ok",
            Self::Warn => "warn",
            Self::Crit => "crit",
            Self::Offline => "off",
            Self::Idle => "idle",
        }
    }
}

/// The same verdict as the attention list, so the two never disagree.
pub fn light(server_id: &str, metrics: Option<&ServerMetrics>, issues: &[Issue]) -> Light {
    let worst = issues
        .iter()
        .filter(|i| i.server_id == server_id)
        .map(|i| i.severity)
        .min();
    match metrics.map(|m| &m.status) {
        Some(Status::Failed(_) | Status::Halted(_)) => Light::Offline,
        // A changed host key answers, but it is an alarm, not a lost server:
        // the attention list marks it critical, so does the lamp.
        Some(Status::Live | Status::HostUnknown | Status::HostChanged) => match worst {
            Some(Severity::Critical) => Light::Crit,
            Some(Severity::Warning) => Light::Warn,
            None => Light::Ok,
        },
        _ => match worst {
            // A missing or deleted key is a warning without metrics.
            Some(_) => Light::Warn,
            None => Light::Idle,
        },
    }
}

/// Instead of numbers, what a server's tooltip says; `None` when the
/// numbers are current. Old numbers of a lost server would look current.
pub fn state(
    server: &Server,
    metrics: Option<&ServerMetrics>,
    issues: &[Issue],
) -> Option<Message> {
    let text = match metrics.map(|m| &m.status) {
        Some(Status::Live) if metrics.and_then(ServerMetrics::latest).is_some() => return None,
        Some(Status::Live) => Text::StatusLive,
        Some(Status::Connecting) => Text::StatusConnecting,
        Some(Status::HostUnknown) => Text::StatusHostUnknown,
        Some(Status::HostChanged) => Text::StatusHostChanged,
        Some(Status::Failed(_)) => Text::StatusOffline,
        Some(Status::Halted(_)) => Text::StatusHalted,
        // Not watched: no key, a deleted key, or not started yet.
        None => {
            return Some(
                issues
                    .iter()
                    .find(|i| i.server_id == server.id)
                    .map(|i| i.text.clone())
                    .unwrap_or_else(|| {
                        if server.key_id.is_none() {
                            Text::IssueNoKey.into()
                        } else {
                            Text::StatusConnecting.into()
                        }
                    }),
            );
        }
    };
    Some(text.into())
}

/// Lit cells of a `cells`-long bar; any load at all lights at least one.
pub fn lit(percent: Option<f32>, cells: usize) -> usize {
    match percent {
        // A bar without cells lights nothing (and `clamp(1, 0)` would panic).
        _ if cells == 0 => 0,
        Some(p) if p > 0.0 => {
            ((p.clamp(0.0, 100.0) / 100.0 * cells as f32).round() as usize).clamp(1, cells)
        }
        _ => 0,
    }
}

pub fn level_class(percent: Option<f32>) -> &'static str {
    match percent {
        Some(p) => Level::of(p).class(),
        None => "none",
    }
}

/// Traffic in four steps for blinking and smoke: idle, light, busy, heavy.
pub fn traffic(rx: Option<f64>, tx: Option<f64>) -> u8 {
    let total = rx.unwrap_or(0.0) + tx.unwrap_or(0.0);
    match total {
        t if t < 8.0 * 1024.0 => 0,
        t if t < 256.0 * 1024.0 => 1,
        t if t < 4.0 * 1024.0 * 1024.0 => 2,
        _ => 3,
    }
}

/// A mosaic cell: empty, four calm shades, or the alarm colours.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Cell {
    Empty,
    Shade(u8),
    Warn,
    Crit,
}

impl Cell {
    pub fn of(percent: Option<f32>) -> Self {
        match percent {
            None => Self::Empty,
            Some(p) => match Level::of(p) {
                Level::Critical => Self::Crit,
                Level::Warning => Self::Warn,
                Level::Normal => Self::Shade(((p.max(0.0) / 20.0) as u8).min(3)),
            },
        }
    }

    pub fn class(self) -> String {
        match self {
            Self::Empty => "empty".into(),
            Self::Shade(n) => format!("s{n}"),
            Self::Warn => "warn".into(),
            Self::Crit => "crit".into(),
        }
    }
}

/// `columns` cells over the whole history window, newest on the right. A
/// cell shows the worst moment in it; the part not yet recorded is empty.
pub fn mosaic_row(history: &History, columns: usize) -> Vec<Cell> {
    let values: Vec<Option<f32>> = history
        .series(|s| {
            let memory = f64::from(s.memory_percent());
            Some(s.cpu_percent.map_or(memory, |c| f64::from(c).max(memory)))
        })
        .into_iter()
        .map(|v| v.map(|v| v as f32))
        .collect();
    let capacity = history.capacity().max(values.len()).max(1);
    let columns = columns.max(1);
    // Slot of each sample within the full window, newest at the end.
    let offset = capacity - values.len();
    let mut cells = vec![None::<f32>; columns];
    for (index, value) in values.into_iter().enumerate() {
        let column = (offset + index) * columns / capacity;
        if let Some(value) = value {
            let cell = &mut cells[column.min(columns - 1)];
            *cell = Some(cell.map_or(value, |c| c.max(value)));
        }
    }
    cells.into_iter().map(Cell::of).collect()
}

pub const FLOORS_MIN: u32 = 2;
pub const FLOORS_MAX: u32 = 10;
pub const WINDOWS_PER_FLOOR: u32 = 2;

/// A city building: CPU raises it, memory lights its windows.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Building {
    pub floors: u32,
    /// Lit or dark per window, bottom floor first, left to right.
    pub windows: Vec<bool>,
    /// 0..=3 puffs.
    pub smoke: u8,
}

pub fn building(cpu: Option<f32>, memory: Option<f32>, smoke: u8) -> Building {
    let span = FLOORS_MAX - FLOORS_MIN;
    let floors = FLOORS_MIN + lit(cpu, span as usize) as u32;
    let total = (floors * WINDOWS_PER_FLOOR) as usize;
    let on = lit(memory, total);
    // Spread the lit windows over the building instead of filling from the
    // bottom, so it looks lived in.
    let windows = (0..total)
        .map(|i| on > 0 && (i * on) / total != ((i + 1) * on) / total)
        .collect();
    Building {
        floors,
        windows,
        smoke: smoke.min(3),
    }
}

#[cfg(test)]
#[path = "tests/pixel.rs"]
mod tests;
