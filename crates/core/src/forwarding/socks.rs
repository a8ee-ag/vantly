//! The server side of a SOCKS5 handshake (no auth, CONNECT only). The target
//! is resolved by the SSH server, so DNS goes through the tunnel too.

use std::time::Duration;
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt};

const VERSION: u8 = 5;
const NO_AUTH: u8 = 0;
const CONNECT: u8 = 1;
/// A client that connects and says nothing must not hold a task and a
/// socket forever.
pub const HANDSHAKE: Duration = if cfg!(test) {
    Duration::from_millis(200)
} else {
    Duration::from_secs(10)
};

/// Reads the greeting and request within `HANDSHAKE`; returns the target
/// `host:port`.
pub async fn accept<S: AsyncRead + AsyncWrite + Unpin>(
    stream: &mut S,
) -> Result<(String, u16), String> {
    tokio::time::timeout(HANDSHAKE, handshake(stream))
        .await
        .unwrap_or_else(|_| Err("the SOCKS handshake timed out".into()))
}

async fn handshake<S: AsyncRead + AsyncWrite + Unpin>(
    stream: &mut S,
) -> Result<(String, u16), String> {
    let io = |e: std::io::Error| e.to_string();
    let mut head = [0u8; 2];
    stream.read_exact(&mut head).await.map_err(io)?;
    if head[0] != VERSION {
        return Err("not SOCKS5".into());
    }
    let mut methods = vec![0u8; usize::from(head[1])];
    stream.read_exact(&mut methods).await.map_err(io)?;
    if !methods.contains(&NO_AUTH) {
        stream.write_all(&[VERSION, 0xFF]).await.map_err(io)?;
        return Err("the client requires a password".into());
    }
    stream.write_all(&[VERSION, NO_AUTH]).await.map_err(io)?;

    let mut request = [0u8; 4];
    stream.read_exact(&mut request).await.map_err(io)?;
    if request[0] != VERSION || request[1] != CONNECT {
        reply(stream, 0x07).await;
        return Err("only CONNECT is supported".into());
    }
    let host = match request[3] {
        1 => {
            let mut ip = [0u8; 4];
            stream.read_exact(&mut ip).await.map_err(io)?;
            std::net::Ipv4Addr::from(ip).to_string()
        }
        3 => {
            let mut len = [0u8; 1];
            stream.read_exact(&mut len).await.map_err(io)?;
            let mut name = vec![0u8; usize::from(len[0])];
            stream.read_exact(&mut name).await.map_err(io)?;
            if name.is_empty() {
                reply(stream, 0x08).await;
                return Err("empty host name".into());
            }
            String::from_utf8(name).map_err(|_| "the host name is not UTF-8".to_owned())?
        }
        4 => {
            let mut ip = [0u8; 16];
            stream.read_exact(&mut ip).await.map_err(io)?;
            std::net::Ipv6Addr::from(ip).to_string()
        }
        _ => {
            reply(stream, 0x08).await;
            return Err("unknown address type".into());
        }
    };
    let mut port = [0u8; 2];
    stream.read_exact(&mut port).await.map_err(io)?;
    Ok((host, u16::from_be_bytes(port)))
}

/// `code` 0 = success, 1 = general failure, 5 = refused, 7/8 = unsupported.
pub async fn reply<S: AsyncWrite + Unpin>(stream: &mut S, code: u8) {
    let _ = stream
        .write_all(&[VERSION, code, 0, 1, 0, 0, 0, 0, 0, 0])
        .await;
}
