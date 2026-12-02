//! What the byte window shows: one piece (the "Pieces" view) or the whole
//! stream, a page at a time, and the bytes under a selection.

use crate::{
    listener::{Conversation, Direction, Event, Protocol, guess, pieces, stream_len, window},
    settings::ByteView,
};

/// Bytes per page of the dump: enough to read, few enough to draw quickly.
pub(super) const PAGE: usize = 2048;
/// Bytes a selection hands to the inspector (base64, copying).
pub(super) const MAX_SELECTED: usize = 64 * 1024;

/// A selection in the bytes of one source: a piece (`Some(entry)`) or the
/// stream (`None`). Bytes are counted from the start of that source.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Selection {
    pub source: Option<u64>,
    pub anchor: usize,
    pub head: usize,
}

impl Selection {
    pub fn at(source: Option<u64>, byte: usize) -> Self {
        Self {
            source,
            anchor: byte,
            head: byte,
        }
    }

    /// First and last selected byte.
    pub fn range(self) -> (usize, usize) {
        (self.anchor.min(self.head), self.anchor.max(self.head))
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub(super) struct Shown {
    pub source: Option<u64>,
    /// Bytes in the whole source.
    pub total: usize,
    pub page: usize,
    pub pages: usize,
    /// The page's first byte in the source.
    pub base: usize,
    /// The page; directions only in the stream view.
    pub bytes: Vec<(u8, Option<Direction>)>,
}

fn data(talk: &Conversation, id: u64) -> Option<&[u8]> {
    match &talk.get(id)?.event {
        Event::Data(_, bytes) => Some(bytes),
        _ => None,
    }
}

/// The newest piece of data, shown until the user picks another.
pub(super) fn newest(talk: &Conversation) -> Option<u64> {
    talk.entries()
        .rev()
        .find(|e| matches!(e.event, Event::Data(..)))
        .map(|e| e.id)
}

/// `page`: `None` is the first page of a piece, the last of the stream
/// (where new data arrives).
pub(super) fn shown(
    talk: &Conversation,
    view: ByteView,
    piece: Option<u64>,
    page: Option<usize>,
) -> Shown {
    let (source, total) = match view {
        ByteView::Chunks => match piece.and_then(|id| data(talk, id).map(|d| (id, d))) {
            Some((id, bytes)) => (Some(id), bytes.len()),
            None => return Shown::default(),
        },
        ByteView::Stream => (None, stream_len(&pieces(talk.entries()))),
    };
    let pages = total.div_ceil(PAGE).max(1);
    let page = page
        .unwrap_or(match view {
            ByteView::Chunks => 0,
            ByteView::Stream => pages - 1,
        })
        .min(pages - 1);
    let base = page * PAGE;
    Shown {
        source,
        total,
        page,
        pages,
        base,
        bytes: slice(talk, source, base, PAGE),
    }
}

/// Up to `len` bytes of a source from `from`.
pub(super) fn slice(
    talk: &Conversation,
    source: Option<u64>,
    from: usize,
    len: usize,
) -> Vec<(u8, Option<Direction>)> {
    match source {
        Some(id) => data(talk, id)
            .and_then(|bytes| bytes.get(from..))
            .map(|rest| rest.iter().take(len).map(|&b| (b, None)).collect())
            .unwrap_or_default(),
        None => window(&pieces(talk.entries()), from, len)
            .into_iter()
            .map(|(b, d)| (b, Some(d)))
            .collect(),
    }
}

/// The protocol of the connection the piece belongs to: the first data each
/// side sent after the last connect before it says the most.
pub(super) fn protocol(talk: &Conversation, piece: Option<u64>) -> Option<Protocol> {
    let id = piece?;
    let direction = match &talk.get(id)?.event {
        Event::Data(direction, _) => *direction,
        _ => return None,
    };
    let opening = talk
        .entries()
        .filter(|e| e.id <= id)
        .rev()
        .take_while(|e| !matches!(e.event, Event::Connected(_)))
        .filter_map(|e| match &e.event {
            Event::Data(d, bytes) if *d == direction => Some(bytes.as_slice()),
            _ => None,
        })
        .last()?;
    guess(opening).or_else(|| data(talk, id).and_then(guess))
}

/// The piece holding byte `offset` of the stream.
pub(super) fn piece_at(talk: &Conversation, offset: usize) -> Option<u64> {
    let pieces = pieces(talk.entries());
    let index = pieces.partition_point(|p| p.offset + p.bytes.len() <= offset);
    pieces.get(index).map(|p| p.entry)
}

#[cfg(test)]
#[path = "../tests/buffer.rs"]
mod tests;
