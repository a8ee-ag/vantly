//! The unlocked session: when the app locks itself. Opening the session key
//! lives in `vantly-secrets`, its texts in `vantly-i18n`.

use std::time::{Duration, Instant, SystemTime};

/// A gap between the wall clock and the monotonic clock this large means the
/// Mac slept (the monotonic clock stops during sleep).
const SLEEP_GAP: Duration = Duration::from_secs(20);

/// Locks after a period without input and after any sleep.
pub struct AutoLock {
    /// `None`: no idle lock; sleep still locks.
    timeout: Option<Duration>,
    activity: Instant,
    activity_wall: SystemTime,
    tick: Instant,
    tick_wall: SystemTime,
}

impl AutoLock {
    pub fn new(minutes: Option<u32>, now: Instant, wall: SystemTime) -> Self {
        Self {
            timeout: Self::timeout(minutes),
            activity: now,
            activity_wall: wall,
            tick: now,
            tick_wall: wall,
        }
    }

    fn timeout(minutes: Option<u32>) -> Option<Duration> {
        minutes.map(|m| Duration::from_secs(u64::from(m.max(1)) * 60))
    }

    /// A new idle limit from the settings; the idle time so far still counts.
    pub fn set_minutes(&mut self, minutes: Option<u32>) {
        self.timeout = Self::timeout(minutes);
    }

    pub fn activity(&mut self, now: Instant, wall: SystemTime) {
        self.activity = now;
        self.activity_wall = wall;
    }

    /// Called periodically; true means lock now.
    pub fn should_lock(&mut self, now: Instant, wall: SystemTime) -> bool {
        let ticked = now.saturating_duration_since(self.tick);
        let ticked_wall = wall.duration_since(self.tick_wall).unwrap_or_default();
        self.tick = now;
        self.tick_wall = wall;
        if ticked_wall.saturating_sub(ticked) >= SLEEP_GAP {
            return true;
        }
        // A clock set backwards counts as no time passed; forwards locks early, which is safe.
        let idle = now
            .saturating_duration_since(self.activity)
            .max(wall.duration_since(self.activity_wall).unwrap_or_default());
        self.timeout.is_some_and(|timeout| idle >= timeout)
    }
}

#[cfg(test)]
#[path = "tests/session.rs"]
mod tests;
