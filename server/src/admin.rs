use std::{
    net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr},
    time::Duration,
};

use futures_util::{SinkExt, StreamExt};
use tether_core::{
    AgentCode, ChannelId, ClientRequest, PROTOCOL_VERSION, Refusal, RelayEvent, Secret,
};
use tokio::time::timeout;
use tokio_tungstenite::{connect_async, tungstenite::Message};

const PATIENCE: Duration = Duration::from_secs(10);

fn local(listen: SocketAddr) -> SocketAddr {
    let ip = match listen.ip() {
        IpAddr::V4(ip) if ip.is_unspecified() => Ipv4Addr::LOCALHOST.into(),
        IpAddr::V6(ip) if ip.is_unspecified() => Ipv6Addr::LOCALHOST.into(),
        ip => ip,
    };
    SocketAddr::new(ip, listen.port())
}

async fn ask(listen: SocketAddr, request: ClientRequest) -> Result<RelayEvent, String> {
    let exchange = async {
        let (mut socket, _) = connect_async(format!("ws://{}/", local(listen)))
            .await
            .map_err(|_| "the relay is not running".to_string())?;
        let text = serde_json::to_string(&request).map_err(|error| error.to_string())?;
        socket
            .send(Message::text(text))
            .await
            .map_err(|error| error.to_string())?;
        while let Some(message) = socket.next().await {
            if let Message::Text(text) = message.map_err(|error| error.to_string())? {
                return serde_json::from_str(&text).map_err(|error| error.to_string());
            }
        }
        Err("the relay closed the connection".to_string())
    };
    timeout(PATIENCE, exchange)
        .await
        .map_err(|_| "the relay did not answer".to_string())?
}

fn explain(event: RelayEvent) -> String {
    match event {
        RelayEvent::Error {
            reason: Refusal::Full,
        } => "the relay has no room for another channel".into(),
        _ => "the relay refused the request".into(),
    }
}

pub async fn new_agent(
    listen: SocketAddr,
    relay: &str,
    relay_key: Secret,
) -> Result<AgentCode, String> {
    let request = ClientRequest::Register {
        version: PROTOCOL_VERSION,
        relay_key,
    };
    match ask(listen, request).await? {
        RelayEvent::Registered { channel, token } => {
            let code = AgentCode {
                relay: relay.into(),
                channel,
                token,
            };
            AgentCode::parse(&code.encode())
                .map_err(|_| "TETHER_PUBLIC_URL must start with wss:// or ws://".into())
        }
        other => Err(explain(other)),
    }
}

pub async fn remove(
    listen: SocketAddr,
    relay_key: Secret,
    channel: ChannelId,
) -> Result<(), String> {
    let request = ClientRequest::Revoke {
        version: PROTOCOL_VERSION,
        relay_key,
        channel,
    };
    match ask(listen, request).await? {
        RelayEvent::Revoked => Ok(()),
        other => Err(explain(other)),
    }
}
