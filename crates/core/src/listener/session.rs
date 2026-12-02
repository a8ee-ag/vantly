//! One listener tab's conversation: who connected, what came and went, in
//! order. Memory only, within a fixed budget: a listener left open on a busy
//! port must not eat the Mac's memory, so the oldest pieces go first.

use std::{collections::VecDeque, fmt, time::SystemTime};

/// The most one piece holds; larger reads and sends are split.
pub const MAX_CHUNK: usize = 64 * 1024;
/// Payload bytes kept per conversation.
pub const MAX_BYTES: usize = 16 * 1024 * 1024;
/// Pieces kept per conversation: a flood of one-byte reads is bounded too.
pub const MAX_ENTRIES: usize = 100_000;

/// Seen from the listener: `In` came from the client, `Out` was sent to it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Direction {
    In,
    Out,
}

/// The client's address as the socket (or the SSH server) reported it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Peer {
    pub host: String,
    pub port: u16,
}

impl fmt::Display for Peer {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.host.contains(':') {
            write!(f, "[{}]:{}", self.host, self.port)
        } else {
            write!(f, "{}:{}", self.host, self.port)
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Event {
    Connected(Peer),
    Data(Direction, Vec<u8>),
    Disconnected,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Entry {
    /// Grows by one per entry and is never reused: a stable key for the
    /// screen even after the oldest entries are dropped.
    pub id: u64,
    pub at: SystemTime,
    pub event: Event,
}

/// What the budget pushed out of the conversation's start.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Dropped {
    pub entries: u64,
    pub bytes: u64,
}

#[derive(Clone, Debug)]
pub struct Conversation {
    entries: VecDeque<Entry>,
    next_id: u64,
    bytes: usize,
    dropped: Dropped,
    max_bytes: usize,
    max_entries: usize,
}

impl Default for Conversation {
    fn default() -> Self {
        Self::with_limits(MAX_BYTES, MAX_ENTRIES)
    }
}

impl Conversation {
    pub fn with_limits(max_bytes: usize, max_entries: usize) -> Self {
        Self {
            entries: VecDeque::new(),
            next_id: 0,
            bytes: 0,
            dropped: Dropped::default(),
            max_bytes,
            max_entries: max_entries.max(1),
        }
    }

    /// Adds an event. Data larger than `MAX_CHUNK` becomes several pieces;
    /// empty data is nothing and is not kept.
    pub fn push(&mut self, at: SystemTime, event: Event) {
        match event {
            Event::Data(direction, bytes) if bytes.len() > MAX_CHUNK => {
                for piece in bytes.chunks(MAX_CHUNK) {
                    self.add(at, Event::Data(direction, piece.to_vec()));
                }
            }
            Event::Data(_, ref bytes) if bytes.is_empty() => {}
            event => self.add(at, event),
        }
        self.trim();
    }

    fn add(&mut self, at: SystemTime, event: Event) {
        if let Event::Data(_, bytes) = &event {
            self.bytes += bytes.len();
        }
        self.entries.push_back(Entry {
            id: self.next_id,
            at,
            event,
        });
        self.next_id += 1;
    }

    /// The newest entry always stays, even when it alone is over the limit.
    fn trim(&mut self) {
        while self.entries.len() > 1
            && (self.bytes > self.max_bytes || self.entries.len() > self.max_entries)
        {
            let Some(gone) = self.entries.pop_front() else {
                break;
            };
            self.dropped.entries += 1;
            if let Event::Data(_, bytes) = gone.event {
                self.bytes -= bytes.len();
                self.dropped.bytes += bytes.len() as u64;
            }
        }
    }

    pub fn entries(&self) -> std::collections::vec_deque::Iter<'_, Entry> {
        self.entries.iter()
    }

    pub fn get(&self, id: u64) -> Option<&Entry> {
        let index = self.entries.binary_search_by_key(&id, |e| e.id).ok()?;
        self.entries.get(index)
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// Payload bytes kept now.
    pub fn bytes(&self) -> usize {
        self.bytes
    }

    pub fn dropped(&self) -> Dropped {
        self.dropped
    }

    /// Empties the conversation; ids keep growing, so old keys never return.
    pub fn clear(&mut self) {
        self.entries.clear();
        self.bytes = 0;
        self.dropped = Dropped::default();
    }
}
