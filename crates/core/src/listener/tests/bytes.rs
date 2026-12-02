use super::{
    Field, HexError, Protocol, base64_decode, guess, hexdump, parse_hex, printable, read,
    text_cells, text_preview, utc_millis, utc_seconds,
};
use std::time::{Duration, UNIX_EPOCH};

/// Copied from `printf 'GET / HTTP/1.1\r\nHost: x\r\n' | hexdump -C`
/// (without its closing offset line).
const HEXDUMP_C: &str = "\
00000000  47 45 54 20 2f 20 48 54  54 50 2f 31 2e 31 0d 0a  |GET / HTTP/1.1..|
00000010  48 6f 73 74 3a 20 78 0d  0a                       |Host: x..|
";

#[test]
fn the_dump_matches_hexdump_c() {
    assert_eq!(hexdump(b"GET / HTTP/1.1\r\nHost: x\r\n"), HEXDUMP_C);
    assert_eq!(hexdump(b""), "");
    assert_eq!(printable(b'a'), 'a');
    assert_eq!(printable(0x7f), '.');
    assert_eq!(printable(0xe2), '.');
}

#[test]
fn hex_is_read_the_ways_people_paste_it() {
    let dead_beef = vec![0xde, 0xad, 0xbe, 0xef];
    for text in [
        "de ad be ef",
        "deadbeef",
        "DE AD BE EF",
        "0xde, 0xad, 0xbe, 0xef",
        "de:ad:be:ef",
        "\\xde\\xad\\xbe\\xef",
        "  dead\nbeef  ",
    ] {
        assert_eq!(parse_hex(text), Ok(dead_beef.clone()), "{text:?}");
    }
    assert_eq!(parse_hex(""), Err(HexError::Empty));
    assert_eq!(parse_hex("  , "), Err(HexError::Empty));
    assert_eq!(parse_hex("a"), Err(HexError::OddDigits));
    assert_eq!(parse_hex("de a"), Err(HexError::OddDigits));
    assert_eq!(parse_hex("zz"), Err(HexError::NotHex('z')));
    assert_eq!(parse_hex("дa"), Err(HexError::NotHex('д')));
    let huge = "00".repeat(super::MAX_CHUNK + 1);
    assert_eq!(parse_hex(&huge), Err(HexError::TooLong));
}

#[test]
fn numbers_are_read_in_both_byte_orders() {
    let bytes = [0x01, 0x02, 0x03, 0x04, 0x05, 0x06, 0x07, 0x08];
    let reading = |field| read(field, &bytes);
    assert_eq!(reading(Field::U8).as_deref(), Some("1"));
    assert_eq!(reading(Field::U16Le).as_deref(), Some("513"));
    assert_eq!(reading(Field::U16Be).as_deref(), Some("258"));
    assert_eq!(reading(Field::U32Be).as_deref(), Some("16909060"));
    assert_eq!(reading(Field::U64Le).as_deref(), Some("578437695752307201"));
    assert_eq!(read(Field::I8, &[0xff]).as_deref(), Some("-1"));
    assert_eq!(read(Field::I16Be, &[0xff, 0xfe]).as_deref(), Some("-2"));
    assert_eq!(
        read(Field::F32Le, &[0, 0, 0x80, 0x3f]).as_deref(),
        Some("1")
    );
    assert_eq!(
        read(Field::F64Be, &2.5f64.to_be_bytes()).as_deref(),
        Some("2.5")
    );
    // Huge and tiny values in short form, not hundreds of digits.
    assert_eq!(
        read(Field::F32Le, &1e20f32.to_le_bytes()).as_deref(),
        Some("1e20")
    );
    assert_eq!(
        read(Field::F64Be, &1.5e-10f64.to_be_bytes()).as_deref(),
        Some("1.5e-10")
    );
    assert_eq!(
        read(Field::F64Le, &f64::NAN.to_le_bytes()).as_deref(),
        Some("NaN")
    );
    assert_eq!(
        read(Field::F32Be, &0.25f32.to_be_bytes()).as_deref(),
        Some("0.25")
    );
    // Too few bytes at the cursor: no reading rather than a made-up one.
    assert_eq!(read(Field::U32Le, &[1, 2, 3]), None);
    assert_eq!(read(Field::U8, &[]), None);
    assert_eq!(Field::ALL.len(), 21);
}

#[test]
fn text_and_times_at_the_cursor() {
    assert_eq!(
        read(Field::Utf8, "яz".as_bytes()).as_deref(),
        Some("я  U+044F")
    );
    assert_eq!(read(Field::Utf8, b"A").as_deref(), Some("A  U+0041"));
    assert_eq!(read(Field::Utf8, b"\n").as_deref(), Some("U+000A"));
    assert_eq!(read(Field::Utf8, &[0xff, 0x41]), None);
    // Half a character at the end of the data.
    assert_eq!(read(Field::Utf8, &[0xd1]), None);

    // Checked with `date -u -r <seconds>`.
    assert_eq!(utc_seconds(1_000_000_000), "2001-09-09 01:46:40 UTC");
    assert_eq!(utc_seconds(951_782_400), "2000-02-29 00:00:00 UTC");
    assert_eq!(
        read(Field::Unix32Be, &1_000_000_000u32.to_be_bytes()).as_deref(),
        Some("2001-09-09 01:46:40 UTC")
    );
    assert_eq!(
        read(Field::Unix32Le, &[0, 0, 0, 0]).as_deref(),
        Some("1970-01-01 00:00:00 UTC")
    );
    assert_eq!(
        utc_millis(UNIX_EPOCH + Duration::from_millis(1_000_000_000_233)),
        "2001-09-09 01:46:40.233 UTC"
    );
    assert_eq!(
        utc_millis(UNIX_EPOCH - Duration::from_millis(1)),
        "1969-12-31 23:59:59.999 UTC"
    );
}

#[test]
fn base64_selections_decode() {
    assert_eq!(base64_decode(b"aGVsbG8="), Some(b"hello".to_vec()));
    assert_eq!(base64_decode(b"aGVsbG8"), Some(b"hello".to_vec()));
    assert_eq!(base64_decode(b"aGVs\r\nbG8="), Some(b"hello".to_vec()));
    // URL-safe alphabet: 0xfb 0xff -> "-_8".
    assert_eq!(base64_decode(b"-_8"), Some(vec![0xfb, 0xff]));
    assert_eq!(base64_decode(b"+/8="), Some(vec![0xfb, 0xff]));
    assert_eq!(base64_decode(b""), None);
    assert_eq!(base64_decode(b"a"), None);
    assert_eq!(base64_decode(b"a!b="), None);
    assert_eq!(base64_decode(b"aGV=sbG8"), None);
}

#[test]
fn well_known_openings_are_recognised() {
    let cases: [(&[u8], Option<Protocol>); 16] = [
        (
            &[0x16, 3, 1, 0x02, 0x00, 1, 0, 1],
            Some(Protocol::TlsClientHello),
        ),
        (
            &[0x16, 3, 3, 0x00, 0x5a, 2, 0, 0],
            Some(Protocol::TlsServerHello),
        ),
        (&[0x15, 3, 3, 0, 2, 2, 40], Some(Protocol::Tls)),
        (b"PRI * HTTP/2.0\r\n\r\nSM\r\n\r\n", Some(Protocol::Http2)),
        (b"GET / HTTP/1.1\r\n", Some(Protocol::HttpRequest)),
        (b"HTTP/1.1 200 OK\r\n", Some(Protocol::HttpResponse)),
        (b"SSH-2.0-OpenSSH_9.6\r\n", Some(Protocol::Ssh)),
        (&[5, 2, 0, 2], Some(Protocol::Socks5)),
        (&[4, 1, 0, 80, 10, 0, 0, 1, 0], Some(Protocol::Socks4)),
        (&[0, 0, 0, 8, 4, 210, 22, 47], Some(Protocol::PostgresTls)),
        (
            &[0, 0, 0, 9, 0, 3, 0, 0, 0],
            Some(Protocol::PostgresStartup),
        ),
        (b"*1\r\n$4\r\nPING\r\n", Some(Protocol::Redis)),
        (b"220 mail.example ESMTP\r\n", Some(Protocol::Banner)),
        (b"hello\n", None),
        (&[5, 3, 0], None),
        (b"", None),
    ];
    for (data, expected) in cases {
        assert_eq!(guess(data), expected, "{data:?}");
    }
}

#[test]
fn the_text_pane_keeps_utf8_above_its_bytes() {
    // "привет?\n" as the user typed it: two bytes per Cyrillic letter.
    let bytes = "привет?\n".as_bytes();
    let cells: String = text_cells(bytes).into_iter().collect();
    assert_eq!(cells, "п р и в е т ?.");
    assert_eq!(text_cells(bytes).len(), bytes.len());
    // Broken or cut sequences fall back to dots, byte by byte.
    assert_eq!(text_cells(&[0xd0]), ['.']);
    assert_eq!(text_cells(&[0xd0, b'A']), ['.', 'A']);
    assert_eq!(text_cells(&[0xff, 0xfe]), ['.', '.']);
    // Three and four bytes.
    assert_eq!(text_cells("€".as_bytes()), ['€', ' ', ' ']);
    assert_eq!(text_cells("🙂".as_bytes()), ['🙂', ' ', ' ', ' ']);

    assert_eq!(text_preview("привет?\n".as_bytes(), 40), "привет?.");
    assert_eq!(text_preview(b"GET /\r\nHost", 6), "GET /.");
}
