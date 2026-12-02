//! Exports to pass a conversation on: a readable text log with hex dumps,
//! and the raw bytes of one side. `.pcap` is in `pcap.rs`.

use super::{Direction, Dropped, Entry, Event, clock::utc_millis, hex::hexdump};
use std::fmt::Write;
use vantly_i18n::{Language, Message, Text};

/// One line per event with its UTC time; data follows as a hex dump. The
/// note about dropped entries comes first, so nobody takes a cut log for
/// the whole conversation.
pub fn to_text<'a>(
    entries: impl IntoIterator<Item = &'a Entry>,
    dropped: Dropped,
    t: Language,
) -> String {
    let mut out = String::new();
    if dropped.entries > 0 {
        let note = Message::from(Text::ListenerDropped)
            .with("entries", dropped.entries)
            .with("bytes", dropped.bytes);
        let _ = writeln!(out, "# {}\n", t.render(&note));
    }
    for entry in entries {
        let at = utc_millis(entry.at);
        let line = match &entry.event {
            Event::Connected(peer) => {
                Message::from(Text::ListenerConnected).with("peer", peer.to_string())
            }
            Event::Disconnected => Text::ListenerDisconnected.into(),
            Event::Data(direction, bytes) => {
                let key = match direction {
                    Direction::In => Text::ListenerReceived,
                    Direction::Out => Text::ListenerSent,
                };
                Message::from(key).with("bytes", bytes.len())
            }
        };
        let _ = writeln!(out, "{at}  {}", t.render(&line));
        if let Event::Data(_, bytes) = &entry.event {
            out.push_str(&hexdump(bytes));
            out.push('\n');
        }
    }
    out
}

/// Everything one side sent, joined, as it went over the wire.
pub fn to_bin<'a>(entries: impl IntoIterator<Item = &'a Entry>, side: Direction) -> Vec<u8> {
    let mut out = Vec::new();
    for entry in entries {
        if let Event::Data(direction, bytes) = &entry.event
            && *direction == side
        {
            out.extend_from_slice(bytes);
        }
    }
    out
}
