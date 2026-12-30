#![allow(dead_code)]

use std::{
    io::Read,
    net::{SocketAddr, TcpListener as StdListener},
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
    sync::{Arc, Mutex},
    time::Duration,
};

use futures_util::{SinkExt, StreamExt};
use serde_json::Value;
use tether_core::{ChannelId, ClientRequest, PROTOCOL_VERSION, Refusal, RelayEvent, Role, Secret};
use tether_relay::{Limits, Relay};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::{TcpListener, TcpStream},
    time::timeout,
};
use tokio_tungstenite::{MaybeTlsStream, WebSocketStream, tungstenite::Message};

const WAIT: Duration = Duration::from_secs(10);
pub const PASSWORD: &str = "correct horse battery staple";

pub struct Scratch(pub PathBuf);

impl Scratch {
    pub fn new() -> Self {
        let name: String = Secret::generate().unwrap().as_bytes()[..8]
            .iter()
            .map(|byte| format!("{byte:02x}"))
            .collect();
        let path = std::env::temp_dir().join(format!("tether-relay-{name}"));
        std::fs::create_dir_all(&path).unwrap();
        Self(path)
    }

    pub fn path(&self) -> &Path {
        &self.0
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

pub fn text(secret: &Secret) -> String {
    serde_json::to_value(secret)
        .unwrap()
        .as_str()
        .unwrap()
        .to_owned()
}

pub async fn start(data: &Path, limits: Limits) -> (String, Relay) {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("ws://{}/", listener.local_addr().unwrap());
    let relay = Relay::open(data, limits).unwrap();
    let router = relay.router(None);
    tokio::spawn(async move { axum::serve(listener, router).await.unwrap() });
    (url, relay)
}

pub async fn http(address: &str, method: &str, path: &str, body: &Value) -> (u16, String) {
    let body = body.to_string();
    let request = format!(
        "{method} {path} HTTP/1.1\r\nhost: {address}\r\ncontent-type: application/json\r\n\
         content-length: {}\r\nconnection: close\r\n\r\n{body}",
        body.len()
    );
    let mut stream = TcpStream::connect(address).await.unwrap();
    stream.write_all(request.as_bytes()).await.unwrap();
    let mut response = String::new();
    stream.read_to_string(&mut response).await.unwrap();
    let status = response.split_whitespace().nth(1).unwrap().parse().unwrap();
    (status, response)
}

pub fn json_body(response: &str) -> Value {
    serde_json::from_str(response.split_once("\r\n\r\n").unwrap().1).unwrap()
}

pub fn free_address() -> SocketAddr {
    StdListener::bind("127.0.0.1:0")
        .unwrap()
        .local_addr()
        .unwrap()
}

pub struct Binary {
    child: Option<Child>,
}

impl Binary {
    pub async fn start(data: &Path, address: SocketAddr) -> Self {
        let child = Command::new(env!("CARGO_BIN_EXE_tether-relay"))
            .env("TETHER_DATA_DIR", data)
            .env("TETHER_LISTEN", address.to_string())
            .env("RUST_LOG", "trace")
            .env("TETHER_ADMIN_PASSWORD", PASSWORD)
            .env("TETHER_PUBLIC_URL", format!("ws://{address}/"))
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        let running = Self { child: Some(child) };
        for _ in 0..200 {
            if TcpStream::connect(address).await.is_ok() {
                return running;
            }
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
        panic!("the relay did not start");
    }

    pub fn stop(mut self) -> String {
        let mut child = self.child.take().unwrap();
        child.kill().unwrap();
        let mut logs = String::new();
        child
            .stdout
            .take()
            .unwrap()
            .read_to_string(&mut logs)
            .unwrap();
        child
            .stderr
            .take()
            .unwrap()
            .read_to_string(&mut logs)
            .unwrap();
        child.wait().unwrap();
        logs
    }
}

impl Drop for Binary {
    fn drop(&mut self) {
        if let Some(child) = &mut self.child {
            let _ = child.kill();
            let _ = child.wait();
        }
    }
}

#[derive(Debug, PartialEq)]
pub enum Received {
    Event(RelayEvent),
    Frame(Vec<u8>),
    Closed,
}

pub struct Client(WebSocketStream<MaybeTlsStream<TcpStream>>);

impl Client {
    pub async fn open(url: &str) -> Self {
        Self(tokio_tungstenite::connect_async(url).await.unwrap().0)
    }

    pub async fn request(&mut self, request: &ClientRequest) {
        self.send_text(serde_json::to_string(request).unwrap())
            .await;
    }

    pub async fn send_text(&mut self, text: String) {
        self.0.send(Message::text(text)).await.unwrap();
    }

    pub async fn send(&mut self, frame: Vec<u8>) {
        self.0.send(Message::binary(frame)).await.unwrap();
    }

    pub async fn try_send(&mut self, frame: Vec<u8>) -> bool {
        self.0.send(Message::binary(frame)).await.is_ok()
    }

    pub async fn next(&mut self) -> Received {
        loop {
            match timeout(WAIT, self.0.next())
                .await
                .expect("relay went quiet")
            {
                Some(Ok(Message::Text(text))) => {
                    return Received::Event(serde_json::from_str(&text).unwrap());
                }
                Some(Ok(Message::Binary(frame))) => return Received::Frame(frame.to_vec()),
                Some(Ok(Message::Ping(_) | Message::Pong(_))) => {}
                _ => return Received::Closed,
            }
        }
    }

    pub async fn frame(&mut self) -> Vec<u8> {
        match self.next().await {
            Received::Frame(frame) => frame,
            other => panic!("expected a frame, got {other:?}"),
        }
    }

    pub async fn expect(&mut self, event: RelayEvent) {
        assert_eq!(self.next().await, Received::Event(event));
    }

    pub async fn refused(&mut self, reason: Refusal) {
        self.expect(RelayEvent::Error { reason }).await;
    }
}

pub fn claim_request(channel: ChannelId, token: &Secret) -> ClientRequest {
    ClientRequest::Claim {
        version: PROTOCOL_VERSION,
        channel,
        token: token.clone(),
    }
}

pub fn leave_request(channel: ChannelId, token: &Secret) -> ClientRequest {
    ClientRequest::Leave {
        version: PROTOCOL_VERSION,
        channel,
        token: token.clone(),
    }
}

pub async fn answer(url: &str, request: &ClientRequest) -> Received {
    let mut client = Client::open(url).await;
    client.request(request).await;
    client.next().await
}

pub async fn claim(url: &str, channel: ChannelId, key: &Secret) -> Secret {
    match answer(url, &claim_request(channel, key)).await {
        Received::Event(RelayEvent::Claimed { token }) => token,
        other => panic!("not claimed: {other:?}"),
    }
}

pub async fn register(url: &str, relay: &Relay) -> (ChannelId, Secret) {
    let (channel, key) = relay.add("").unwrap();
    (channel, claim(url, channel, &key).await)
}

pub fn join_request(role: Role, channel: ChannelId, token: &Secret) -> ClientRequest {
    ClientRequest::Join {
        version: PROTOCOL_VERSION,
        role,
        channel,
        token: token.clone(),
    }
}

pub async fn join(url: &str, role: Role, channel: ChannelId, token: &Secret) -> (Client, bool) {
    let mut client = Client::open(url).await;
    client.request(&join_request(role, channel, token)).await;
    match client.next().await {
        Received::Event(RelayEvent::Joined { peer_present }) => (client, peer_present),
        other => panic!("not joined: {other:?}"),
    }
}

pub type Recording = Arc<Mutex<Vec<Vec<u8>>>>;

pub async fn recording_proxy(upstream: String) -> (String, Recording) {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("ws://{}/", listener.local_addr().unwrap());
    let recording: Recording = Arc::default();
    let shared = recording.clone();
    tokio::spawn(async move {
        loop {
            let (stream, _) = listener.accept().await.unwrap();
            let (upstream, recording) = (upstream.clone(), shared.clone());
            tokio::spawn(async move {
                let client = tokio_tungstenite::accept_async(stream).await.unwrap();
                let (server, _) = tokio_tungstenite::connect_async(&upstream).await.unwrap();
                let (mut client_out, mut client_in) = client.split();
                let (mut server_out, mut server_in) = server.split();
                let up = async {
                    while let Some(Ok(message)) = client_in.next().await {
                        recording
                            .lock()
                            .unwrap()
                            .push(message.clone().into_data().to_vec());
                        if server_out.send(message).await.is_err() {
                            break;
                        }
                    }
                };
                let down = async {
                    while let Some(Ok(message)) = server_in.next().await {
                        recording
                            .lock()
                            .unwrap()
                            .push(message.clone().into_data().to_vec());
                        if client_out.send(message).await.is_err() {
                            break;
                        }
                    }
                };
                tokio::select! { _ = up => {}, _ = down => {} }
            });
        }
    });
    (url, recording)
}
