//! The listener (`nc -l`): one conversation per tab, kept in memory only,
//! and what the byte window shows about it: hex, readings at the cursor, a
//! guess at the protocol, and exports for passing it on.
//! Everything public is listed here; the files are private.

mod clock;
mod control;
mod export;
mod exposure;
mod guess;
mod hex;
mod inspect;
mod local;
mod packet;
mod pcap;
mod remote;
mod serve;
mod session;
mod stream;

pub use clock::{utc_millis, utc_seconds};
pub use control::{Command, Listener, Options, Reach, Update, Updates};
pub use export::{to_bin, to_text};
pub use exposure::{Exposure, SOCKETS_COMMAND, exposure};
pub use guess::{Protocol, guess};
pub use hex::{HexError, ROW, hexdump, parse_hex, printable, text_cells, text_preview};
pub use inspect::{Field, base64_decode, read};
pub use pcap::to_pcap;
pub use session::{
    Conversation, Direction, Dropped, Entry, Event, MAX_BYTES, MAX_CHUNK, MAX_ENTRIES, Peer,
};
pub use stream::{Piece, pieces, stream_len, window};

#[cfg(test)]
#[path = "tests/session.rs"]
mod session_tests;

#[cfg(test)]
#[path = "tests/bytes.rs"]
mod bytes_tests;

#[cfg(test)]
#[path = "tests/export.rs"]
mod export_tests;

#[cfg(test)]
#[path = "tests/local.rs"]
mod local_tests;

#[cfg(test)]
#[path = "tests/exposure.rs"]
mod exposure_tests;

#[cfg(test)]
#[path = "tests/stream.rs"]
mod stream_tests;
