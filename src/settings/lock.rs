//! The "Lock screen" settings group.

use super::{RainDensity, RainSpeed};
use serde::{Deserialize, Serialize};

/// Minutes without input before locking; 0 is "never" (sleep and a locked
/// screen still lock).
pub const AUTOLOCK_CHOICES: [u32; 5] = [5, 15, 30, 60, 0];
pub const DEFAULT_AUTOLOCK: u32 = 15;

/// The "Lock screen" settings group.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct LockSettings {
    #[serde(default = "on")]
    pub rain: bool,
    #[serde(default)]
    pub speed: RainSpeed,
    #[serde(default)]
    pub density: RainDensity,
    #[serde(default = "on")]
    pub easter_eggs: bool,
    #[serde(default = "default_autolock")]
    pub autolock_minutes: u32,
}

fn on() -> bool {
    true
}

fn default_autolock() -> u32 {
    DEFAULT_AUTOLOCK
}

impl Default for LockSettings {
    fn default() -> Self {
        Self {
            rain: true,
            speed: RainSpeed::default(),
            density: RainDensity::default(),
            easter_eggs: true,
            autolock_minutes: DEFAULT_AUTOLOCK,
        }
    }
}

impl LockSettings {
    /// Idle minutes before locking, `None` for never. A value outside the
    /// choices (a hand-edited file) means the default.
    pub fn autolock(&self) -> Option<u32> {
        let minutes = if AUTOLOCK_CHOICES.contains(&self.autolock_minutes) {
            self.autolock_minutes
        } else {
            DEFAULT_AUTOLOCK
        };
        (minutes > 0).then_some(minutes)
    }
}
