use serde::{Deserialize, Serialize};
use tether_core::{
    ChannelId, ClientRequest, KeyPair, PROTOCOL_VERSION, PairingCode, PublicKey, RelayEvent,
    Secret, SetupString,
};

use crate::{LinkError, socket::Socket};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Pairing {
    pub relay: String,
    pub relay_key: Secret,
    pub channel: ChannelId,
    pub token: Secret,
    pub private_key: Secret,
    pub public_key: PublicKey,
    pub psk: Secret,
    pub phone: Option<PublicKey>,
}

impl Pairing {
    pub async fn create(setup: &SetupString) -> Result<Self, LinkError> {
        let request = ClientRequest::Register {
            version: PROTOCOL_VERSION,
            relay_key: setup.relay_key.clone(),
        };
        let mut socket = Socket::open(&setup.relay, &request).await?;
        let RelayEvent::Registered { channel, token } = socket.event().await? else {
            return Err(LinkError::Protocol);
        };
        let keys = KeyPair::generate()?;
        Ok(Self {
            relay: setup.relay.clone(),
            relay_key: setup.relay_key.clone(),
            channel,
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

    pub async fn revoke(&self) -> Result<(), LinkError> {
        let request = ClientRequest::Revoke {
            version: PROTOCOL_VERSION,
            relay_key: self.relay_key.clone(),
            channel: self.channel,
        };
        let mut socket = Socket::open(&self.relay, &request).await?;
        match socket.event().await? {
            RelayEvent::Revoked => Ok(()),
            _ => Err(LinkError::Protocol),
        }
    }
}
