//! Human-readable numbers for the screens.

use vantly_i18n::{Language, Text};

const UNITS: [Text; 5] = [
    Text::UnitB,
    Text::UnitKb,
    Text::UnitMb,
    Text::UnitGb,
    Text::UnitTb,
];

/// Binary units, one decimal below 10, e.g. "1.5 ГБ" / "1.5 GB".
pub fn bytes(language: Language, value: f64) -> String {
    let mut value = value.max(0.0);
    let mut unit = 0;
    while value >= 1024.0 && unit < UNITS.len() - 1 {
        value /= 1024.0;
        unit += 1;
    }
    let name = language.text(UNITS[unit]);
    if unit == 0 || value >= 10.0 {
        format!("{value:.0} {name}")
    } else {
        format!("{value:.1} {name}")
    }
}

pub fn kilobytes(language: Language, kb: u64) -> String {
    bytes(language, kb as f64 * 1024.0)
}

pub fn rate(language: Language, per_sec: Option<f64>) -> String {
    match per_sec {
        Some(value) => format!(
            "{}{}",
            bytes(language, value),
            language.text(Text::PerSecond)
        ),
        None => "—".to_owned(),
    }
}

pub fn percent(value: Option<f32>) -> String {
    match value {
        Some(value) => format!("{:.0}%", value.clamp(0.0, 100.0)),
        None => "—".to_owned(),
    }
}

/// "12 д 3 ч" / "12 d 3 h", "3 ч 5 мин", "7 мин".
pub fn uptime(language: Language, secs: u64) -> String {
    let days = secs / 86_400;
    let hours = secs % 86_400 / 3_600;
    let minutes = secs % 3_600 / 60;
    let (d, h, m) = (
        language.text(Text::UnitDay),
        language.text(Text::UnitHour),
        language.text(Text::UnitMinute),
    );
    if days > 0 {
        format!("{days} {d} {hours} {h}")
    } else if hours > 0 {
        format!("{hours} {h} {minutes} {m}")
    } else {
        format!("{minutes} {m}")
    }
}

/// How alarming a usage level is; drives the colour.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Level {
    Normal,
    Warning,
    Critical,
}

impl Level {
    pub fn of(percent: f32) -> Self {
        if percent >= 90.0 {
            Self::Critical
        } else if percent >= 80.0 {
            Self::Warning
        } else {
            Self::Normal
        }
    }

    pub fn class(self) -> &'static str {
        match self {
            Self::Normal => "ok",
            Self::Warning => "warn",
            Self::Critical => "crit",
        }
    }
}
