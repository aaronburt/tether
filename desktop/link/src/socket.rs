use std::time::Duration;

use futures_util::{SinkExt, StreamExt};
use tether_core::{ClientRequest, RelayEvent};
use tokio::{net::TcpStream, time::timeout};
use tokio_tungstenite::{
    MaybeTlsStream, WebSocketStream, connect_async, tungstenite::Message as Frame,
};

use crate::LinkError;

const CONNECT: Duration = Duration::from_secs(15);

pub enum Incoming {
    Event(RelayEvent),
    Frame(Vec<u8>),
    Ping,
    Pong(u64),
    Alive,
}

pub struct Socket(WebSocketStream<MaybeTlsStream<TcpStream>>);

fn network(error: impl std::fmt::Display) -> LinkError {
    LinkError::Network(error.to_string())
}

impl Socket {
    pub async fn open(relay: &str, request: &ClientRequest) -> Result<Self, LinkError> {
        let (stream, _) = timeout(CONNECT, connect_async(relay))
            .await
            .map_err(network)?
            .map_err(network)?;
        let mut socket = Self(stream);
        let text = serde_json::to_string(request).map_err(|_| LinkError::Protocol)?;
        socket.0.send(Frame::text(text)).await.map_err(network)?;
        Ok(socket)
    }

    pub async fn send(&mut self, frame: Vec<u8>) -> Result<(), LinkError> {
        self.0.send(Frame::binary(frame)).await.map_err(network)
    }

    pub async fn ping(&mut self, sequence: u64) -> Result<(), LinkError> {
        self.0
            .send(Frame::Ping(sequence.to_be_bytes().to_vec().into()))
            .await
            .map_err(network)
    }

    pub async fn next(&mut self, silence: Duration) -> Result<Incoming, LinkError> {
        let message = timeout(silence, self.0.next())
            .await
            .map_err(network)?
            .ok_or_else(|| network("the connection closed"))?
            .map_err(network)?;
        match message {
            Frame::Text(text) => match serde_json::from_str(&text) {
                Ok(RelayEvent::Error { reason }) => Err(LinkError::Refused(reason)),
                Ok(event) => Ok(Incoming::Event(event)),
                Err(_) => Err(LinkError::Protocol),
            },
            Frame::Binary(frame) => Ok(Incoming::Frame(frame.to_vec())),
            Frame::Ping(_) => Ok(Incoming::Ping),
            Frame::Pong(bytes) => Ok(match bytes[..].try_into() {
                Ok(id) => Incoming::Pong(u64::from_be_bytes(id)),
                Err(_) => Incoming::Alive,
            }),
            Frame::Close(_) => Err(network("the connection closed")),
            _ => Ok(Incoming::Alive),
        }
    }

    pub async fn event(&mut self) -> Result<RelayEvent, LinkError> {
        loop {
            match self.next(CONNECT).await? {
                Incoming::Event(event) => return Ok(event),
                Incoming::Alive | Incoming::Ping | Incoming::Pong(_) => {}
                Incoming::Frame(_) => return Err(LinkError::Protocol),
            }
        }
    }
}
