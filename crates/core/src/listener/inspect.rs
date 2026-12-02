//! The data inspector: what the bytes at the cursor mean as numbers, text or
//! a time, and base64 decoding of a selection.

use super::clock::utc_seconds;

/// One reading of the bytes at the cursor. The names are notation (`u16 LE`),
/// the same in every language.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Field {
    U8,
    I8,
    U16Le,
    U16Be,
    I16Le,
    I16Be,
    U32Le,
    U32Be,
    I32Le,
    I32Be,
    U64Le,
    U64Be,
    I64Le,
    I64Be,
    F32Le,
    F32Be,
    F64Le,
    F64Be,
    Utf8,
    Unix32Le,
    Unix32Be,
}

impl Field {
    pub const ALL: [Field; 21] = [
        Self::U8,
        Self::I8,
        Self::U16Le,
        Self::U16Be,
        Self::I16Le,
        Self::I16Be,
        Self::U32Le,
        Self::U32Be,
        Self::I32Le,
        Self::I32Be,
        Self::U64Le,
        Self::U64Be,
        Self::I64Le,
        Self::I64Be,
        Self::F32Le,
        Self::F32Be,
        Self::F64Le,
        Self::F64Be,
        Self::Utf8,
        Self::Unix32Le,
        Self::Unix32Be,
    ];

    pub fn notation(self) -> &'static str {
        match self {
            Self::U8 => "u8",
            Self::I8 => "i8",
            Self::U16Le => "u16 LE",
            Self::U16Be => "u16 BE",
            Self::I16Le => "i16 LE",
            Self::I16Be => "i16 BE",
            Self::U32Le => "u32 LE",
            Self::U32Be => "u32 BE",
            Self::I32Le => "i32 LE",
            Self::I32Be => "i32 BE",
            Self::U64Le => "u64 LE",
            Self::U64Be => "u64 BE",
            Self::I64Le => "i64 LE",
            Self::I64Be => "i64 BE",
            Self::F32Le => "f32 LE",
            Self::F32Be => "f32 BE",
            Self::F64Le => "f64 LE",
            Self::F64Be => "f64 BE",
            Self::Utf8 => "UTF-8",
            Self::Unix32Le => "unix32 LE",
            Self::Unix32Be => "unix32 BE",
        }
    }
}

fn take<const N: usize>(bytes: &[u8]) -> Option<[u8; N]> {
    bytes.get(..N)?.try_into().ok()
}

/// `field` read from the start of `bytes` (the cursor onwards), or `None`
/// when there are too few bytes or they are not valid for it.
pub fn read(field: Field, bytes: &[u8]) -> Option<String> {
    Some(match field {
        Field::U8 => take::<1>(bytes)?[0].to_string(),
        Field::I8 => i8::from_le_bytes(take(bytes)?).to_string(),
        Field::U16Le => u16::from_le_bytes(take(bytes)?).to_string(),
        Field::U16Be => u16::from_be_bytes(take(bytes)?).to_string(),
        Field::I16Le => i16::from_le_bytes(take(bytes)?).to_string(),
        Field::I16Be => i16::from_be_bytes(take(bytes)?).to_string(),
        Field::U32Le => u32::from_le_bytes(take(bytes)?).to_string(),
        Field::U32Be => u32::from_be_bytes(take(bytes)?).to_string(),
        Field::I32Le => i32::from_le_bytes(take(bytes)?).to_string(),
        Field::I32Be => i32::from_be_bytes(take(bytes)?).to_string(),
        Field::U64Le => u64::from_le_bytes(take(bytes)?).to_string(),
        Field::U64Be => u64::from_be_bytes(take(bytes)?).to_string(),
        Field::I64Le => i64::from_le_bytes(take(bytes)?).to_string(),
        Field::I64Be => i64::from_be_bytes(take(bytes)?).to_string(),
        Field::F32Le => float(f32::from_le_bytes(take(bytes)?)),
        Field::F32Be => float(f32::from_be_bytes(take(bytes)?)),
        Field::F64Le => float(f64::from_le_bytes(take(bytes)?)),
        Field::F64Be => float(f64::from_be_bytes(take(bytes)?)),
        Field::Utf8 => utf8_char(bytes)?,
        Field::Unix32Le => utc_seconds(i64::from(u32::from_le_bytes(take(bytes)?))),
        Field::Unix32Be => utc_seconds(i64::from(u32::from_be_bytes(take(bytes)?))),
    })
}

/// Plain for everyday sizes, `1.5e-10` otherwise: random bytes read as a
/// float are often huge or tiny, and their plain form runs for hundreds of
/// digits.
fn float<F: Into<f64> + std::fmt::Display + std::fmt::LowerExp + Copy>(value: F) -> String {
    let size = value.into().abs();
    if size == 0.0 || !size.is_finite() || (1e-4..1e15).contains(&size) {
        format!("{value}")
    } else {
        format!("{value:e}")
    }
}

/// The character starting at the cursor and its code point; control
/// characters only as the code point, so nothing invisible is shown.
fn utf8_char(bytes: &[u8]) -> Option<String> {
    let longest = bytes.len().min(4);
    let c = (1..=longest)
        .find_map(|n| std::str::from_utf8(&bytes[..n]).ok())?
        .chars()
        .next()?;
    let code = u32::from(c);
    Some(if c.is_control() {
        format!("U+{code:04X}")
    } else {
        format!("{c}  U+{code:04X}")
    })
}

/// Base64 (standard or URL-safe, padding optional, line breaks ignored) as
/// bytes; `None` when the selection is not base64.
pub fn base64_decode(text: &[u8]) -> Option<Vec<u8>> {
    let mut out = Vec::with_capacity(text.len() * 3 / 4);
    let (mut acc, mut bits, mut digits, mut padded) = (0u32, 0u32, 0usize, false);
    for &c in text {
        let value = match c {
            b'A'..=b'Z' => c - b'A',
            b'a'..=b'z' => c - b'a' + 26,
            b'0'..=b'9' => c - b'0' + 52,
            b'+' | b'-' => 62,
            b'/' | b'_' => 63,
            b'=' => {
                padded = true;
                continue;
            }
            b' ' | b'\t' | b'\r' | b'\n' => continue,
            _ => return None,
        };
        // Data after padding is not base64.
        if padded {
            return None;
        }
        acc = acc << 6 | u32::from(value);
        bits += 6;
        digits += 1;
        if bits >= 8 {
            bits -= 8;
            out.push((acc >> bits) as u8);
            acc &= (1 << bits) - 1;
        }
    }
    (digits > 0 && digits % 4 != 1).then_some(out)
}
