//! What Rust and xterm.js say to each other, and the output batching.

use crate::terminal::{Event, Events};
use serde::{Deserialize, Serialize};

/// Messages from xterm.js.
#[derive(Debug, Deserialize, PartialEq)]
#[serde(tag = "type", rename_all = "lowercase")]
pub(in crate::terminal) enum FromPage {
    Size {
        cols: u32,
        rows: u32,
    },
    Input {
        data: String,
    },
    /// Raw bytes from xterm.js `onBinary`: legacy (non-SGR) mouse reports in
    /// mc, htop, vim. Sent as numbers: as a string they would be re-encoded
    /// to UTF-8 and bytes above 127 would turn into two.
    Binary {
        data: Vec<u8>,
    },
    /// An OSC 8 link the user clicked; checked by `link_target` before use.
    Link {
        url: String,
    },
    /// xterm.js finished writing one `Out`.
    Ack,
}

/// The longest link we pass on; real ones are far shorter.
const MAX_LINK: usize = 2048;

/// A clicked link the system browser may open: `http`/`https` only, no
/// spaces or control characters, a host after the scheme. Anything else
/// (`file:`, `javascript:`, custom app schemes) is ignored: the link text
/// comes from whatever the server printed.
pub(in crate::terminal) fn link_target(url: &str) -> Option<&str> {
    if url.len() > MAX_LINK || url.chars().any(|c| c.is_control() || c.is_whitespace()) {
        return None;
    }
    let lower = url.get(..8).unwrap_or(url).to_ascii_lowercase();
    let rest = if lower.starts_with("https://") {
        &url[8..]
    } else if lower.starts_with("http://") {
        &url[7..]
    } else {
        return None;
    };
    let host = rest.split(['/', '?', '#']).next().unwrap_or_default();
    (!host.is_empty() && !host.starts_with('@')).then_some(url)
}

/// `Out` messages xterm.js may hold unwritten: more waits for its `Ack`, so a
/// flood can't pile up in the page.
pub(super) const IN_FLIGHT: usize = 8;
/// Output pieces waiting together are sent as one message up to this size.
pub(in crate::terminal) const BATCH: usize = 64 * 1024;

/// Joins output that is already waiting, up to `BATCH`. Anything else that
/// turns up is handed back to go next, in order.
pub(in crate::terminal) fn batch(mut data: String, events: &mut Events) -> (String, Option<Event>) {
    while data.len() < BATCH {
        match events.try_recv() {
            Ok(Event::Output(more)) => data.push_str(&more),
            Ok(other) => return (data, Some(other)),
            Err(_) => break,
        }
    }
    (data, None)
}

/// Messages to xterm.js.
#[derive(Serialize)]
#[serde(tag = "type", rename_all = "lowercase")]
pub(super) enum ToPage {
    /// Shell output; xterm.js acknowledges each one (see `IN_FLIGHT`).
    Out {
        data: String,
    },
    /// Our own line (connecting, ended); not acknowledged.
    Note {
        data: String,
    },
    Clear,
    /// A link `link_target` accepted: the page navigates to it, and the
    /// desktop shell hands http(s) navigation to the system browser instead
    /// of leaving the app page.
    Open {
        url: String,
    },
}

pub(super) fn notice(text: &str) -> ToPage {
    ToPage::Note {
        data: format!("\r\n\x1b[2m{text}\x1b[0m\r\n"),
    }
}

pub(super) fn failure(text: &str) -> ToPage {
    ToPage::Note {
        data: format!("\r\n\x1b[31m{text}\x1b[0m\r\n"),
    }
}
