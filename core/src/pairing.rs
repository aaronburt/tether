use std::net::{IpAddr, SocketAddr};

use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD};
use serde::{Deserialize, Serialize, de::DeserializeOwned};
use zeroize::Zeroizing;

use crate::{ChannelId, Error, PublicKey, Secret};

const KEY_PREFIX: &str = "tether-key:1:";
const PAIR_PREFIX: &str = "tether-pair:1:";
const DIRECT_PREFIX: &str = "tether-direct:1:";
const MAX_CODE: usize = 4096;
const MAX_RELAY: usize = 2048;
pub const MAX_ADDRESSES: usize = 4;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SetupKey {
    pub relay: String,
    pub channel: ChannelId,
    pub token: Secret,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PairingCode {
    pub relay: String,
    pub channel: ChannelId,
    pub token: Secret,
    pub desktop_key: PublicKey,
    pub psk: Secret,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DirectCode {
    pub addresses: Vec<SocketAddr>,
    pub channel: ChannelId,
    pub desktop_key: PublicKey,
    pub psk: Secret,
}

pub(crate) enum ScannedCode {
    Relay(PairingCode),
    Direct(DirectCode),
}

fn is_local(address: IpAddr) -> bool {
    match address.to_canonical() {
        IpAddr::V4(address) => address.is_private() || address.is_link_local(),
        IpAddr::V6(address) => address.is_unique_local() || address.is_unicast_link_local(),
    }
}

fn is_local_relay(relay: &str) -> bool {
    let host = relay
        .split_once("://")
        .and_then(|(_, rest)| rest.split(['/', '?', '#']).next())
        .unwrap_or_default();
    if let Ok(address) = host.parse::<SocketAddr>() {
        return is_local(address.ip());
    }
    let name = match host.rsplit_once(':') {
        Some((name, port)) if port.bytes().all(|byte| byte.is_ascii_digit()) => name,
        _ => host,
    };
    match name.trim_matches(['[', ']']).parse() {
        Ok(address) => is_local(address),
        Err(_) => name.to_ascii_lowercase().ends_with(".local"),
    }
}

impl ScannedCode {
    pub fn parse(code: &str) -> Result<Self, Error> {
        if code.trim_start().starts_with(DIRECT_PREFIX) {
            DirectCode::parse(code).map(Self::Direct)
        } else {
            PairingCode::parse(code).map(Self::Relay)
        }
    }

    pub fn channel(&self) -> &ChannelId {
        match self {
            Self::Relay(code) => &code.channel,
            Self::Direct(code) => &code.channel,
        }
    }

    pub fn desktop_key(&self) -> &PublicKey {
        match self {
            Self::Relay(code) => &code.desktop_key,
            Self::Direct(code) => &code.desktop_key,
        }
    }

    pub fn psk(&self) -> &Secret {
        match self {
            Self::Relay(code) => &code.psk,
            Self::Direct(code) => &code.psk,
        }
    }

    pub fn urls(&self) -> Vec<String> {
        match self {
            Self::Relay(code) => vec![code.relay.clone()],
            Self::Direct(code) => code
                .addresses
                .iter()
                .map(|address| format!("ws://{address}/"))
                .collect(),
        }
    }

    pub fn needs_local_network(&self) -> bool {
        match self {
            Self::Relay(code) => is_local_relay(&code.relay),
            Self::Direct(code) => code.addresses.iter().any(|address| is_local(address.ip())),
        }
    }
}

fn valid_relay(relay: &str) -> bool {
    let host = relay
        .strip_prefix("wss://")
        .or_else(|| relay.strip_prefix("ws://"));
    relay.len() <= MAX_RELAY
        && host.is_some_and(|h| !h.is_empty() && !h.starts_with('/'))
        && !relay.chars().any(|c| c.is_whitespace() || c.is_control())
}

fn encode<T: Serialize>(prefix: &str, value: &T) -> String {
    let json = Zeroizing::new(serde_json::to_vec(value).expect("plain struct"));
    format!("{prefix}{}", URL_SAFE_NO_PAD.encode(json.as_slice()))
}

fn decode<T: DeserializeOwned>(prefix: &str, code: &str) -> Result<T, Error> {
    let code = code.trim();
    if code.len() > MAX_CODE {
        return Err(Error::InvalidCode);
    }
    let body = code.strip_prefix(prefix).ok_or(Error::InvalidCode)?;
    let json = Zeroizing::new(
        URL_SAFE_NO_PAD
            .decode(body)
            .map_err(|_| Error::InvalidCode)?,
    );
    serde_json::from_slice(&json).map_err(|_| Error::InvalidCode)
}

impl SetupKey {
    pub fn encode(&self) -> String {
        encode(KEY_PREFIX, self)
    }

    pub fn parse(code: &str) -> Result<Self, Error> {
        let value: Self = decode(KEY_PREFIX, code)?;
        valid_relay(&value.relay)
            .then_some(value)
            .ok_or(Error::InvalidCode)
    }
}

impl PairingCode {
    pub fn encode(&self) -> String {
        encode(PAIR_PREFIX, self)
    }

    pub fn parse(code: &str) -> Result<Self, Error> {
        let value: Self = decode(PAIR_PREFIX, code)?;
        valid_relay(&value.relay)
            .then_some(value)
            .ok_or(Error::InvalidCode)
    }
}

impl DirectCode {
    pub fn encode(&self) -> String {
        encode(DIRECT_PREFIX, self)
    }

    pub fn parse(code: &str) -> Result<Self, Error> {
        let value: Self = decode(DIRECT_PREFIX, code)?;
        let reachable = |address: &SocketAddr| {
            address.port() != 0 && !address.ip().is_unspecified() && !address.ip().is_multicast()
        };
        ((1..=MAX_ADDRESSES).contains(&value.addresses.len())
            && value.addresses.iter().all(reachable))
        .then_some(value)
        .ok_or(Error::InvalidCode)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;

    fn pairing() -> PairingCode {
        PairingCode {
            relay: "wss://relay.example.com".into(),
            channel: ChannelId::generate().unwrap(),
            token: Secret::generate().unwrap(),
            desktop_key: PublicKey::from_bytes([7; 32]),
            psk: Secret::generate().unwrap(),
        }
    }

    #[test]
    fn codes_survive_a_round_trip_and_cannot_be_swapped() {
        let code = pairing();
        assert_eq!(PairingCode::parse(&code.encode()).unwrap(), code);

        let key = SetupKey {
            relay: "ws://192.168.1.5:8080".into(),
            channel: ChannelId::generate().unwrap(),
            token: Secret::generate().unwrap(),
        };
        assert_eq!(
            SetupKey::parse(&format!(" {}\n", key.encode())).unwrap(),
            key
        );
        assert_eq!(PairingCode::parse(&key.encode()), Err(Error::InvalidCode));
        assert_eq!(SetupKey::parse(&code.encode()), Err(Error::InvalidCode));
    }

    #[test]
    fn non_websocket_relays_are_refused() {
        for relay in ["https://x", "wss://", "wss:///path", "wss://a b"] {
            let mut code = pairing();
            code.relay = relay.into();
            assert_eq!(
                PairingCode::parse(&code.encode()),
                Err(Error::InvalidCode),
                "{relay}"
            );
        }
    }

    fn direct(addresses: &[&str]) -> DirectCode {
        DirectCode {
            addresses: addresses.iter().map(|text| text.parse().unwrap()).collect(),
            channel: ChannelId::generate().unwrap(),
            desktop_key: PublicKey::from_bytes([7; 32]),
            psk: Secret::generate().unwrap(),
        }
    }

    #[test]
    fn a_direct_code_survives_a_round_trip_and_is_no_relay_code() {
        let code = direct(&["192.168.1.20:30001", "203.0.113.9:30001"]);
        let text = code.encode();
        assert_eq!(DirectCode::parse(&format!(" {text}\n")).unwrap(), code);
        assert_eq!(PairingCode::parse(&text), Err(Error::InvalidCode));
        assert_eq!(SetupKey::parse(&text), Err(Error::InvalidCode));
        assert_eq!(
            DirectCode::parse(&pairing().encode()),
            Err(Error::InvalidCode)
        );

        let scanned = ScannedCode::parse(&text).unwrap();
        assert_eq!(
            scanned.urls(),
            ["ws://192.168.1.20:30001/", "ws://203.0.113.9:30001/"]
        );
        assert!(scanned.needs_local_network());
    }

    #[test]
    fn a_direct_code_needs_a_few_real_addresses() {
        for addresses in [
            &[][..],
            &["192.168.1.20:0"],
            &["0.0.0.0:30001"],
            &["224.0.0.1:30001"],
            &["10.0.0.1:1"; MAX_ADDRESSES + 1],
        ] {
            assert_eq!(
                DirectCode::parse(&direct(addresses).encode()),
                Err(Error::InvalidCode),
                "{addresses:?}"
            );
        }
        let named = serde_json::json!({
            "addresses": ["evil.example:30001"],
            "channel": ChannelId::generate().unwrap(),
            "desktop_key": PublicKey::from_bytes([7; 32]),
            "psk": Secret::generate().unwrap(),
        });
        assert_eq!(
            DirectCode::parse(&encode(DIRECT_PREFIX, &named)),
            Err(Error::InvalidCode)
        );
    }

    #[test]
    fn only_addresses_at_home_need_the_local_network() {
        for (relay, local) in [
            ("ws://192.168.1.5:8080", true),
            ("ws://10.0.0.2/path", true),
            ("ws://[fd00::1]:8080", true),
            ("ws://[fe80::1]", true),
            ("ws://homeassistant.local:8080", true),
            ("wss://relay.example.com", false),
            ("ws://203.0.113.9:8080", false),
            ("ws://[2001:db8::1]:8080", false),
        ] {
            let mut code = pairing();
            code.relay = relay.into();
            assert_eq!(
                ScannedCode::Relay(code).needs_local_network(),
                local,
                "{relay}"
            );
        }
        assert!(!ScannedCode::Direct(direct(&["203.0.113.9:30001"])).needs_local_network());
    }

    #[test]
    fn secrets_are_not_printed() {
        let printed = format!("{:?}", pairing());
        assert!(printed.contains("Secret(..)"));
    }

    proptest! {
        #[test]
        fn random_strings_never_panic(text in "\\PC{0,200}") {
            let _ = PairingCode::parse(&text);
            let _ = SetupKey::parse(&format!("{KEY_PREFIX}{text}"));
            let _ = DirectCode::parse(&format!("{DIRECT_PREFIX}{text}"));
        }
    }
}
