use serde::{Deserialize, Serialize};

use crate::{ChannelId, Role, Secret};

#[derive(Debug, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
pub enum ClientRequest {
    Register {
        version: u8,
        relay_key: Secret,
    },
    Revoke {
        version: u8,
        relay_key: Secret,
        channel: ChannelId,
    },
    List {
        version: u8,
        relay_key: Secret,
    },
    Label {
        version: u8,
        relay_key: Secret,
        channel: ChannelId,
        label: String,
    },
    Join {
        version: u8,
        role: Role,
        channel: ChannelId,
        token: Secret,
    },
}

impl ClientRequest {
    pub fn version(&self) -> u8 {
        match self {
            Self::Register { version, .. }
            | Self::Revoke { version, .. }
            | Self::List { version, .. }
            | Self::Label { version, .. }
            | Self::Join { version, .. } => *version,
        }
    }
}

pub const MAX_LABEL: usize = 40;

pub fn valid_label(label: &str) -> bool {
    label.chars().count() <= MAX_LABEL && !label.chars().any(char::is_control)
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChannelSummary {
    pub channel: ChannelId,
    pub label: String,
    pub added: u64,
    pub phone: bool,
    pub desktop: bool,
}

#[derive(Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum RelayEvent {
    Registered { channel: ChannelId, token: Secret },
    Revoked,
    Channels { channels: Vec<ChannelSummary> },
    Labelled,
    Joined { peer_present: bool },
    Peer { present: bool },
    Error { reason: Refusal },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Refusal {
    BadRequest,
    Version,
    Refused,
    Replaced,
    RateLimited,
    TooSlow,
    Full,
}
