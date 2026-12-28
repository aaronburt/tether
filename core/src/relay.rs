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
            | Self::Join { version, .. } => *version,
        }
    }
}

#[derive(Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum RelayEvent {
    Registered { channel: ChannelId, token: Secret },
    Revoked,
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
