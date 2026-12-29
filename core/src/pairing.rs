use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD};
use serde::{Deserialize, Serialize, de::DeserializeOwned};
use zeroize::Zeroizing;

use crate::{ChannelId, Error, PublicKey, Secret};

const SETUP_PREFIX: &str = "tether-setup:1:";
const PAIR_PREFIX: &str = "tether-pair:1:";
const AGENT_PREFIX: &str = "tether-agent:1:";
const MAX_CODE: usize = 4096;
const MAX_RELAY: usize = 2048;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SetupString {
    pub relay: String,
    pub relay_key: Secret,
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
pub struct AgentCode {
    pub relay: String,
    pub channel: ChannelId,
    pub token: Secret,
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

impl SetupString {
    pub fn encode(&self) -> String {
        encode(SETUP_PREFIX, self)
    }

    pub fn parse(code: &str) -> Result<Self, Error> {
        let value: Self = decode(SETUP_PREFIX, code)?;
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

impl AgentCode {
    pub fn encode(&self) -> String {
        encode(AGENT_PREFIX, self)
    }

    pub fn parse(code: &str) -> Result<Self, Error> {
        let value: Self = decode(AGENT_PREFIX, code)?;
        valid_relay(&value.relay)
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

        let setup = SetupString {
            relay: "ws://192.168.1.5:8080".into(),
            relay_key: Secret::generate().unwrap(),
        };
        assert_eq!(
            SetupString::parse(&format!(" {}\n", setup.encode())).unwrap(),
            setup
        );
        assert_eq!(PairingCode::parse(&setup.encode()), Err(Error::InvalidCode));
        assert_eq!(SetupString::parse(&code.encode()), Err(Error::InvalidCode));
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

    #[test]
    fn an_agent_code_is_its_own_kind_and_carries_no_relay_key() {
        let agent = AgentCode {
            relay: "wss://relay.example.com".into(),
            channel: ChannelId::generate().unwrap(),
            token: Secret::generate().unwrap(),
        };
        let text = agent.encode();
        assert_eq!(AgentCode::parse(&format!("{text}\n")).unwrap(), agent);
        assert_eq!(SetupString::parse(&text), Err(Error::InvalidCode));
        assert_eq!(PairingCode::parse(&text), Err(Error::InvalidCode));
        assert_eq!(
            AgentCode::parse(&pairing().encode()),
            Err(Error::InvalidCode)
        );

        let with_key = encode(
            AGENT_PREFIX,
            &serde_json::json!({
                "relay": agent.relay,
                "channel": agent.channel,
                "token": agent.token,
                "relay_key": agent.token,
            }),
        );
        assert_eq!(AgentCode::parse(&with_key), Err(Error::InvalidCode));

        let unsafe_relay = AgentCode {
            relay: "https://relay.example.com".into(),
            ..agent
        };
        assert_eq!(
            AgentCode::parse(&unsafe_relay.encode()),
            Err(Error::InvalidCode)
        );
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
            let _ = AgentCode::parse(&format!("{AGENT_PREFIX}{text}"));
            let _ = SetupString::parse(&format!("{SETUP_PREFIX}{text}"));
        }
    }
}
