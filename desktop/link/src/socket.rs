use std::time::Duration;

use futures_util::{SinkExt, StreamExt};
use tether_core::{ClientRequest, MAX_FRAME, RelayEvent};
use tokio::{
    net::TcpStream,
    time::{Instant, timeout, timeout_at},
};
use tokio_tungstenite::{
    MaybeTlsStream, WebSocketStream, accept_async_with_config, connect_async,
    tungstenite::{Message as Frame, protocol::WebSocketConfig},
};

use crate::LinkError;

const CONNECT: Duration = Duration::from_secs(15);
const SEND: Duration = Duration::from_secs(30);

pub enum Incoming {
    Event(RelayEvent),
    Frame(Vec<u8>),
    Ping,
    Pong(u64),
    Alive,
}

pub struct Socket {
    stream: WebSocketStream<MaybeTlsStream<TcpStream>>,
    heard: Instant,
}

fn network(error: impl std::fmt::Display) -> LinkError {
    LinkError::Network(error.to_string())
}

impl Socket {
    pub async fn open(relay: &str, request: &ClientRequest) -> Result<Self, LinkError> {
        let (stream, _) = timeout(CONNECT, connect_async(relay))
            .await
            .map_err(network)?
            .map_err(network)?;
        let mut socket = Self::new(stream);
        let text = serde_json::to_string(request).map_err(|_| LinkError::Protocol)?;
        socket.write(Frame::text(text)).await?;
        Ok(socket)
    }

    pub async fn accept(stream: TcpStream) -> Result<Self, LinkError> {
        stream.set_nodelay(true).map_err(network)?;
        let limits = WebSocketConfig::default()
            .max_message_size(Some(MAX_FRAME))
            .max_frame_size(Some(MAX_FRAME));
        accept_async_with_config(MaybeTlsStream::Plain(stream), Some(limits))
            .await
            .map(Self::new)
            .map_err(network)
    }

    fn new(stream: WebSocketStream<MaybeTlsStream<TcpStream>>) -> Self {
        Self {
            stream,
            heard: Instant::now(),
        }
    }

    async fn write(&mut self, frame: Frame) -> Result<(), LinkError> {
        timeout(SEND, self.stream.send(frame))
            .await
            .map_err(network)?
            .map_err(network)
    }

    pub async fn send(&mut self, frame: Vec<u8>) -> Result<(), LinkError> {
        self.write(Frame::binary(frame)).await
    }

    pub async fn ping(&mut self, sequence: u64) -> Result<(), LinkError> {
        self.write(Frame::Ping(sequence.to_be_bytes().to_vec().into()))
            .await
    }

    pub async fn next(&mut self, silence: Duration) -> Result<Incoming, LinkError> {
        let message = timeout_at(self.heard + silence, self.stream.next())
            .await
            .map_err(network)?
            .ok_or_else(|| network("the connection closed"))?
            .map_err(network)?;
        self.heard = Instant::now();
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

    pub async fn frame(&mut self) -> Result<Vec<u8>, LinkError> {
        loop {
            match self.next(CONNECT).await? {
                Incoming::Frame(frame) => return Ok(frame),
                Incoming::Alive | Incoming::Ping | Incoming::Pong(_) => {}
                Incoming::Event(_) => return Err(LinkError::Protocol),
            }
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
