//! A guess at the protocol from the first bytes a side sent. Only a hint for
//! the screen: it looks at a few well-known openings and nothing else.

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Protocol {
    TlsClientHello,
    TlsServerHello,
    /// Another TLS record (alert, change cipher spec, application data).
    Tls,
    Http2,
    HttpRequest,
    HttpResponse,
    Ssh,
    Socks5,
    Socks4,
    PostgresStartup,
    PostgresTls,
    Redis,
    /// A numbered text greeting like `220 mail ESMTP` (SMTP, FTP).
    Banner,
}

const METHODS: [&[u8]; 9] = [
    b"GET ",
    b"POST ",
    b"PUT ",
    b"DELETE ",
    b"HEAD ",
    b"OPTIONS ",
    b"PATCH ",
    b"CONNECT ",
    b"TRACE ",
];

pub fn guess(data: &[u8]) -> Option<Protocol> {
    // TLS record: content type 20..=23, version 3.x.
    if let [kind @ 0x14..=0x17, 3, minor, ..] = data
        && *minor <= 4
    {
        return Some(match (kind, data.get(5)) {
            (0x16, Some(1)) => Protocol::TlsClientHello,
            (0x16, Some(2)) => Protocol::TlsServerHello,
            _ => Protocol::Tls,
        });
    }
    if data.starts_with(b"PRI * HTTP/2.0") {
        return Some(Protocol::Http2);
    }
    if data.starts_with(b"SSH-") {
        return Some(Protocol::Ssh);
    }
    if data.starts_with(b"HTTP/1.") || data.starts_with(b"HTTP/2 ") {
        return Some(Protocol::HttpResponse);
    }
    if METHODS.iter().any(|method| data.starts_with(method)) {
        return Some(Protocol::HttpRequest);
    }
    if let Some(found) = postgres(data) {
        return Some(found);
    }
    match data {
        // Version 5, then exactly as many methods as announced.
        [5, count, rest @ ..] if *count >= 1 && rest.len() == usize::from(*count) => {
            return Some(Protocol::Socks5);
        }
        // Version 4, CONNECT or BIND, port, address, a NUL-ended user id.
        [4, 1 | 2, rest @ ..] if rest.len() >= 7 && rest.last() == Some(&0) => {
            return Some(Protocol::Socks4);
        }
        [b'*', digit, ..] if digit.is_ascii_digit() && data.ends_with(b"\r\n") => {
            return Some(Protocol::Redis);
        }
        [a, b, c, b' ' | b'-', ..]
            if [a, b, c].iter().all(|d| d.is_ascii_digit()) && data.ends_with(b"\r\n") =>
        {
            return Some(Protocol::Banner);
        }
        _ => {}
    }
    None
}

/// The two openings a PostgreSQL client sends: a startup message (protocol
/// 3.0) or a request to switch to TLS.
fn postgres(data: &[u8]) -> Option<Protocol> {
    let length = u32::from_be_bytes(data.get(..4)?.try_into().ok()?);
    let code = u32::from_be_bytes(data.get(4..8)?.try_into().ok()?);
    match code {
        80_877_103 if length == 8 => Some(Protocol::PostgresTls),
        0x0003_0000 if (8..=10_000).contains(&length) => Some(Protocol::PostgresStartup),
        _ => None,
    }
}
