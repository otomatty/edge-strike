//! 接続先にはルートだけを受け付ける。部屋・試合条件はゲーム側で組み立てる。
use std::{net::Ipv6Addr, str::FromStr};
use tokio_tungstenite::tungstenite::http::uri::Authority;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Endpoint(String);

impl Endpoint {
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl Default for Endpoint {
    fn default() -> Self {
        Self("ws://127.0.0.1:8790".into())
    }
}

fn valid_host(host: &str) -> bool {
    if let Some(addr) = host.strip_prefix('[').and_then(|s| s.strip_suffix(']')) {
        return addr.parse::<Ipv6Addr>().is_ok();
    }
    host.len() <= 253
        && host.split('.').all(|part| {
            (1..=63).contains(&part.len())
                && !part.starts_with('-')
                && !part.ends_with('-')
                && part.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
        })
}

impl FromStr for Endpoint {
    type Err = &'static str;

    fn from_str(text: &str) -> Result<Self, Self::Err> {
        const INVALID: &str = "接続先のルートを wss またはローカルの ws で指定してください";
        let root = text.strip_suffix('/').unwrap_or(text);
        let (scheme, raw) = root.split_once("://").ok_or(INVALID)?;
        if raw.contains('@') {
            return Err(INVALID);
        }
        let authority: Authority = raw.parse().map_err(|_| INVALID)?;
        let host = authority.host();
        // Authority は利用者名を許し、範囲外のポートも省略と同様に扱うため、残りも確認する。
        let tail = raw.strip_prefix(host).ok_or(INVALID)?;
        let valid_port = tail.strip_prefix(':').is_some_and(|port| {
            port.bytes().all(|b| b.is_ascii_digit()) && matches!(authority.port_u16(), Some(1..))
        });
        if !valid_host(host) || !(tail.is_empty() || valid_port) {
            return Err(INVALID);
        }
        let local = matches!(host, "127.0.0.1" | "[::1]") || host.eq_ignore_ascii_case("localhost");
        if scheme != "wss" && !(scheme == "ws" && local) {
            return Err(INVALID);
        }
        Ok(Self(root.to_owned()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn permits_secure_roots_and_plain_loopback() {
        for root in [
            "ws://127.0.0.1:8791",
            "ws://[::1]:1",
            "ws://localhost",
            "wss://match-2.example.com:65535",
            "wss://[2001:db8::1]",
        ] {
            assert_eq!(root.parse::<Endpoint>().unwrap().as_str(), root);
            assert_eq!(
                format!("{root}/").parse::<Endpoint>().unwrap().as_str(),
                root
            );
        }
    }

    #[test]
    fn rejects_credentials_invalid_authorities_remote_plaintext_and_route_overrides() {
        for invalid in [
            "",
            "wss://",
            "http://localhost",
            "ws://example.com",
            "ws://localhost.example.com",
            "ws://127.0.0.1@example.org",
            "wss://user:secret@example.org",
            "wss://@x",
            "wss://x:",
            "wss://x:0",
            "wss://x:65536",
            "wss://x:port",
            "wss://x@x:1234",
            "wss://x:+80",
            "wss://-x",
            "wss://a..b",
            "wss://[bad]",
            "wss://a b",
            "wss://x\n",
            "wss://x//",
            "wss://x/path",
            "wss://x?map=duel",
            "wss://x/#a",
            "wss://x#fragment",
        ] {
            assert!(invalid.parse::<Endpoint>().is_err(), "{invalid:?}");
        }
    }
}
