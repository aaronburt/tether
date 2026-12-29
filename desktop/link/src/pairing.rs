use serde::{Deserialize, Serialize};
use tether_core::{
    ChannelId, ChannelSummary, ClientRequest, KeyPair, PROTOCOL_VERSION, PairingCode, PublicKey,
    RelayEvent, Secret, SetupString,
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

    pub fn setup(&self) -> SetupString {
        SetupString {
            relay: self.relay.clone(),
            relay_key: self.relay_key.clone(),
        }
    }

    pub async fn revoke(&self) -> Result<(), LinkError> {
        revoke_channel(&self.setup(), self.channel).await
    }
}

async fn ask(setup: &SetupString, request: ClientRequest) -> Result<RelayEvent, LinkError> {
    Socket::open(&setup.relay, &request).await?.event().await
}

pub async fn list_channels(setup: &SetupString) -> Result<Vec<ChannelSummary>, LinkError> {
    let request = ClientRequest::List {
        version: PROTOCOL_VERSION,
        relay_key: setup.relay_key.clone(),
    };
    match ask(setup, request).await? {
        RelayEvent::Channels { channels } => Ok(channels),
        _ => Err(LinkError::Protocol),
    }
}

pub async fn label_channel(
    setup: &SetupString,
    channel: ChannelId,
    label: &str,
) -> Result<(), LinkError> {
    let request = ClientRequest::Label {
        version: PROTOCOL_VERSION,
        relay_key: setup.relay_key.clone(),
        channel,
        label: label.to_owned(),
    };
    match ask(setup, request).await? {
        RelayEvent::Labelled => Ok(()),
        _ => Err(LinkError::Protocol),
    }
}

pub async fn revoke_channel(setup: &SetupString, channel: ChannelId) -> Result<(), LinkError> {
    let request = ClientRequest::Revoke {
        version: PROTOCOL_VERSION,
        relay_key: setup.relay_key.clone(),
        channel,
    };
    match ask(setup, request).await? {
        RelayEvent::Revoked => Ok(()),
        _ => Err(LinkError::Protocol),
    }
}
