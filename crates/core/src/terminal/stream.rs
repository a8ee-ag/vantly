//! Pure helpers for the shell stream: UTF-8 split across packets and the
//! moment to wipe the login banner.

use std::time::{Duration, Instant};

/// Turns raw bytes into text without breaking a character cut between two
/// packets; invalid bytes become U+FFFD.
#[derive(Default)]
pub struct Utf8Stream {
    pending: Vec<u8>,
}

impl Utf8Stream {
    /// One pass over the bytes and one `drain`: a long run of invalid bytes
    /// (a binary `cat`) costs linear time, not a re-scan per bad byte.
    pub fn push(&mut self, bytes: &[u8]) -> String {
        self.pending.extend_from_slice(bytes);
        let mut text = String::with_capacity(self.pending.len());
        let mut consumed = 0;
        for chunk in self.pending.utf8_chunks() {
            text.push_str(chunk.valid());
            consumed += chunk.valid().len();
            let invalid = chunk.invalid();
            if invalid.is_empty() {
                continue;
            }
            // An unfinished character at the very end: wait for the rest.
            let at_end = consumed + invalid.len() == self.pending.len();
            let unfinished = std::str::from_utf8(invalid).is_err_and(|e| e.error_len().is_none());
            if at_end && unfinished {
                break;
            }
            text.push(char::REPLACEMENT_CHARACTER);
            consumed += invalid.len();
        }
        self.pending.drain(..consumed);
        text
    }
}

/// After the banner (MOTD) stops for `QUIET`, the screen is wiped locally,
/// leaving only the prompt. Nothing is sent to the server.
pub const QUIET: Duration = Duration::from_millis(300);
/// A shell that keeps printing is left alone after this.
pub const GIVE_UP: Duration = Duration::from_secs(3);

pub struct Settle {
    started: Instant,
    last_output: Option<Instant>,
    done: bool,
}

impl Settle {
    pub fn new(now: Instant) -> Self {
        Self {
            started: now,
            last_output: None,
            done: false,
        }
    }

    pub fn output(&mut self, now: Instant) {
        self.last_output = Some(now);
    }

    /// The user typed first: never wipe what they are doing.
    pub fn input(&mut self) {
        self.done = true;
    }

    /// When to look again; `None` once settled.
    pub fn deadline(&self) -> Option<Instant> {
        if self.done {
            return None;
        }
        let limit = self.started + GIVE_UP;
        Some(match self.last_output {
            Some(last) => (last + QUIET).min(limit),
            None => limit,
        })
    }

    /// Called at the deadline: `true` means wipe now. Fires at most once.
    pub fn fire(&mut self, now: Instant) -> bool {
        let Some(deadline) = self.deadline() else {
            return false;
        };
        if now < deadline {
            return false;
        }
        self.done = true;
        // At `GIVE_UP` a still-printing shell is not quiet: leave it.
        self.last_output.is_some_and(|last| now >= last + QUIET)
    }
}
