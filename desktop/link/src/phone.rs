use std::time::Duration;

use tether_core::{
    ClientRequest, Initiator, KeyPair, Message, MessageId, PROTOCOL_VERSION, PairingCode,
    RelayEvent, Role, Session,
};

use crate::{
    LinkError,
    socket::{Incoming, Socket},
};

pub struct TestPhone {
    socket: Socket,
    session: Session,
    patience: Duration,
}

async fn frame(socket: &mut Socket, patience: Duration) -> Result<Vec<u8>, LinkError> {
    loop {
        match socket.next(patience).await? {
            Incoming::Frame(frame) => return Ok(frame),
            Incoming::Alive | Incoming::Ping | Incoming::Pong(_) => {}
            Incoming::Event(_) => return Err(LinkError::Protocol),
        }
    }
}

impl TestPhone {
    pub async fn connect(
        code: &PairingCode,
        keys: &KeyPair,
        patience: Duration,
    ) -> Result<Self, LinkError> {
        let request = ClientRequest::Join {
            version: PROTOCOL_VERSION,
            role: Role::Phone,
            channel: code.channel,
            token: code.token.clone(),
        };
        let mut socket = Socket::open(&code.relay, &request).await?;
        let RelayEvent::Joined { mut peer_present } = socket.event().await? else {
            return Err(LinkError::Protocol);
        };
        while !peer_present {
            if let RelayEvent::Peer { present } = socket.event().await? {
                peer_present = present;
            }
        }
        let (initiator, first) =
            Initiator::start(keys, &code.desktop_key, &code.psk, &code.channel)?;
        socket.send(first).await?;
        let mut session = initiator.finish(&frame(&mut socket, patience).await?)?;
        let hello = Message::hello(vec!["notifications".into()])?;
        socket.send(session.send(&hello)?).await?;
        Ok(Self {
            socket,
            session,
            patience,
        })
    }

    pub async fn send(&mut self, message: &Message) -> Result<(), LinkError> {
        let sealed = self.session.send(message)?;
        self.socket.send(sealed).await
    }

    pub async fn acknowledged(&mut self) -> Result<MessageId, LinkError> {
        let sealed = frame(&mut self.socket, self.patience).await?;
        match self.session.receive(&sealed)? {
            Message::Ack { of, .. } => Ok(of),
            _ => Err(LinkError::Protocol),
        }
    }
}
