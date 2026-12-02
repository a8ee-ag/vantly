//! Names of the protocols the guess recognises.

use crate::{i18n::Text, listener::Protocol};

pub(super) fn protocol_name(found: Protocol) -> Text {
    match found {
        Protocol::TlsClientHello => Text::ProtoTlsClientHello,
        Protocol::TlsServerHello => Text::ProtoTlsServerHello,
        Protocol::Tls => Text::ProtoTls,
        Protocol::Http2 => Text::ProtoHttp2,
        Protocol::HttpRequest => Text::ProtoHttpRequest,
        Protocol::HttpResponse => Text::ProtoHttpResponse,
        Protocol::Ssh => Text::ProtoSsh,
        Protocol::Socks5 => Text::ProtoSocks5,
        Protocol::Socks4 => Text::ProtoSocks4,
        Protocol::PostgresStartup => Text::ProtoPostgres,
        Protocol::PostgresTls => Text::ProtoPostgresTls,
        Protocol::Redis => Text::ProtoRedis,
        Protocol::Banner => Text::ProtoBanner,
    }
}
