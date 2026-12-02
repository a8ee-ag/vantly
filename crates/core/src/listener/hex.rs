//! Hex dumps, and bytes typed in hex for a reply.

use super::MAX_CHUNK;
use std::fmt::Write;
use vantly_i18n::{Message, Text};

/// Bytes per dump row.
pub const ROW: usize = 16;

/// The ASCII column: printable ASCII as is, anything else as a dot.
pub fn printable(byte: u8) -> char {
    if (0x20..0x7f).contains(&byte) {
        char::from(byte)
    } else {
        '.'
    }
}

/// One character per byte for the text pane: printable ASCII as is, a
/// UTF-8 character on its first byte with blanks on the rest (so it stays
/// above its bytes in the hex pane), a dot for anything else.
pub fn text_cells(bytes: &[u8]) -> Vec<char> {
    let mut cells = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        let width = match bytes[i] {
            0xc2..=0xdf => 2,
            0xe0..=0xef => 3,
            0xf0..=0xf4 => 4,
            _ => 1,
        };
        let decoded = (width > 1)
            .then(|| bytes.get(i..i + width))
            .flatten()
            .and_then(|sequence| std::str::from_utf8(sequence).ok())
            .and_then(|text| text.chars().next())
            .filter(|c| !c.is_control());
        match decoded {
            Some(c) => {
                cells.push(c);
                cells.extend(std::iter::repeat_n(' ', width - 1));
                i += width;
            }
            None => {
                cells.push(printable(bytes[i]));
                i += 1;
            }
        }
    }
    cells
}

/// The start of some data as one line of text: UTF-8 where it decodes,
/// control characters as dots.
pub fn text_preview(bytes: &[u8], chars: usize) -> String {
    String::from_utf8_lossy(bytes)
        .chars()
        .take(chars)
        .map(|c| if c.is_control() { '.' } else { c })
        .collect()
}

/// The `hexdump -C` layout: offset, 16 bytes with a gap after 8, ASCII.
pub fn hexdump(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len().div_ceil(ROW) * 78);
    for (row, chunk) in bytes.chunks(ROW).enumerate() {
        let _ = write!(out, "{:08x}  ", row * ROW);
        for i in 0..ROW {
            match chunk.get(i) {
                Some(byte) => {
                    let _ = write!(out, "{byte:02x} ");
                }
                None => out.push_str("   "),
            }
            if i == 7 {
                out.push(' ');
            }
        }
        out.push_str(" |");
        out.extend(chunk.iter().map(|&b| printable(b)));
        out.push_str("|\n");
    }
    out
}

#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum HexError {
    #[error("no hex digits")]
    Empty,
    #[error("odd number of hex digits")]
    OddDigits,
    #[error("not a hex digit: {0:?}")]
    NotHex(char),
    #[error("more than {MAX_CHUNK} bytes")]
    TooLong,
}

impl From<&HexError> for Message {
    fn from(error: &HexError) -> Self {
        match error {
            HexError::Empty => Text::HexEmpty.into(),
            HexError::OddDigits => Text::HexOddDigits.into(),
            HexError::NotHex(c) => Message::from(Text::HexNotDigit).with("char", c.to_string()),
            HexError::TooLong => Message::from(Text::HexTooLong).with("max", MAX_CHUNK),
        }
    }
}

impl From<HexError> for Message {
    fn from(error: HexError) -> Self {
        Message::from(&error)
    }
}

/// Hex as people paste it: `de ad be ef`, `deadbeef`, `0xde, 0xad`,
/// `de:ad`, `\xde\xad`. Every group needs whole bytes: `a` alone is refused
/// rather than guessed as `0a`.
pub fn parse_hex(text: &str) -> Result<Vec<u8>, HexError> {
    let text = text.replace("\\x", " ");
    let mut bytes = Vec::new();
    for group in text.split(|c: char| c.is_whitespace() || c == ',' || c == ':') {
        let group = group
            .strip_prefix("0x")
            .or_else(|| group.strip_prefix("0X"))
            .unwrap_or(group);
        let mut digits = Vec::with_capacity(group.len());
        for c in group.chars() {
            digits.push(c.to_digit(16).ok_or(HexError::NotHex(c))? as u8);
        }
        if digits.len() % 2 == 1 {
            return Err(HexError::OddDigits);
        }
        bytes.extend(digits.chunks(2).map(|pair| pair[0] << 4 | pair[1]));
        if bytes.len() > MAX_CHUNK {
            return Err(HexError::TooLong);
        }
    }
    if bytes.is_empty() {
        return Err(HexError::Empty);
    }
    Ok(bytes)
}
