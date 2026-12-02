//! The conversation as one byte stream, for the "Stream" view: where each
//! piece starts, and any window of it with each byte's direction, without
//! copying the whole conversation (up to 16 MB) on every redraw.

use super::{Direction, Entry, Event};

/// One data entry's place in the stream.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Piece<'a> {
    pub entry: u64,
    pub direction: Direction,
    /// Where it starts in the stream.
    pub offset: usize,
    pub bytes: &'a [u8],
}

/// The data entries in order, each with its offset in the stream.
pub fn pieces<'a>(entries: impl IntoIterator<Item = &'a Entry>) -> Vec<Piece<'a>> {
    let mut offset = 0;
    let mut out = Vec::new();
    for entry in entries {
        if let Event::Data(direction, bytes) = &entry.event {
            out.push(Piece {
                entry: entry.id,
                direction: *direction,
                offset,
                bytes,
            });
            offset += bytes.len();
        }
    }
    out
}

/// The stream's length in bytes.
pub fn stream_len(pieces: &[Piece<'_>]) -> usize {
    pieces.last().map_or(0, |p| p.offset + p.bytes.len())
}

/// Up to `len` bytes from `start`, each with its direction.
pub fn window(pieces: &[Piece<'_>], start: usize, len: usize) -> Vec<(u8, Direction)> {
    let mut out = Vec::with_capacity(len.min(stream_len(pieces).saturating_sub(start)));
    let first = pieces.partition_point(|p| p.offset + p.bytes.len() <= start);
    for piece in &pieces[first..] {
        let at = start + out.len();
        if out.len() >= len {
            break;
        }
        let from = at.saturating_sub(piece.offset);
        let take = (piece.bytes.len() - from).min(len - out.len());
        out.extend(
            piece.bytes[from..from + take]
                .iter()
                .map(|&b| (b, piece.direction)),
        );
    }
    out
}
