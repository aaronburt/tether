use serde::{Deserialize, Serialize};
use tether_core::{
    ChannelId, ClientRequest, KeyPair, PROTOCOL_VERSION, PairingCode, PublicKey, RelayEvent,
    Secret, SetupKey,
};

use crate::{LinkError, socket::Socket};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Pairing {
    pub relay: String,
    pub channel: ChannelId,
    pub token: Secret,
    pub private_key: Secret,
    pub public_key: PublicKey,
    pub psk: Secret,
    pub phone: Option<PublicKey>,
}

impl Pairing {
    pub async fn create(key: &SetupKey) -> Result<Self, LinkError> {
        let request = ClientRequest::Claim {
            version: PROTOCOL_VERSION,
            channel: key.channel,
            token: key.token.clone(),
        };
        let mut socket = Socket::open(&key.relay, &request).await?;
        let RelayEvent::Claimed { token } = socket.event().await? else {
            return Err(LinkError::Protocol);
        };
        let keys = KeyPair::generate()?;
        Ok(Self {
            relay: key.relay.clone(),
            channel: key.channel,
            token,
            private_key: keys.private().clone(),
            public_key: *keys.public(),
            psk: Secret::generate()?,
            phone: None,
        })
    }

    pub fn code(&self) -> PairingCode {
        PairingCode {
            relay: self.relay.clone(),
            channel: self.channel,
            token: self.token.clone(),
            desktop_key: self.public_key,
            psk: self.psk.clone(),
        }
    }

    pub(crate) fn keys(&self) -> KeyPair {
        KeyPair::from_parts(self.private_key.clone(), self.public_key)
    }

    pub async fn leave(&self) -> Result<(), LinkError> {
        let request = ClientRequest::Leave {
            version: PROTOCOL_VERSION,
            channel: self.channel,
            token: self.token.clone(),
        };
        let mut socket = Socket::open(&self.relay, &request).await?;
        match socket.event().await? {
            RelayEvent::Left => Ok(()),
            _ => Err(LinkError::Protocol),
        }
    }
}
