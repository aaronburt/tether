mod admin;
mod hub;
mod store;

use std::{
    io,
    path::Path,
    sync::{
        Arc, Mutex,
        atomic::{AtomicU64, Ordering},
    },
    time::Duration,
};

use axum::{
    Router,
    extract::{
        State, WebSocketUpgrade,
        ws::{Message, WebSocket},
    },
    response::Response,
    routing::get,
};
use futures_util::{SinkExt, StreamExt};
use tether_core::{
    ChannelId, ChannelSummary, ClientRequest, MAX_FRAME, PROTOCOL_VERSION, Refusal, RelayEvent,
    Role, Secret, valid_label,
};
use tokio::{
    sync::{Semaphore, mpsc, oneshot},
    time::{Instant, interval, timeout},
};

pub use admin::{Admin, MIN_ADMIN_PASSWORD};
pub use store::load_or_create_relay_key;

use hub::{Hub, Member, Outbound, QUEUE};

#[derive(Debug, Clone)]
pub struct Limits {
    pub connections: usize,
    pub frames_per_second: f64,
    pub frame_burst: f64,
    pub hello_timeout: Duration,
    pub ping_every: Duration,
    pub idle_timeout: Duration,
}

impl Default for Limits {
    fn default() -> Self {
        Self {
            connections: 256,
            frames_per_second: 100.0,
            frame_burst: 500.0,
            hello_timeout: Duration::from_secs(10),
            ping_every: Duration::from_secs(20),
            idle_timeout: Duration::from_secs(60),
        }
    }
}

struct Relay {
    key_hash: Secret,
    limits: Limits,
    channels: Mutex<store::Channels>,
    hub: Mutex<Hub>,
    slots: Arc<Semaphore>,
    next_id: AtomicU64,
}

pub fn app(data_dir: &Path, relay_key: &Secret, limits: Limits) -> io::Result<Router> {
    app_with_admin(data_dir, relay_key, limits, None)
}

pub fn app_with_admin(
    data_dir: &Path,
    relay_key: &Secret,
    limits: Limits,
    admin: Option<Admin>,
) -> io::Result<Router> {
    let relay = Arc::new(Relay {
        key_hash: store::hash(relay_key),
        channels: Mutex::new(store::Channels::open(data_dir)?),
        hub: Mutex::default(),
        slots: Arc::new(Semaphore::new(limits.connections)),
        next_id: AtomicU64::new(0),
        limits,
    });
    let router = Router::new()
        .route("/", get(upgrade))
        .route("/health", get(|| async { "ok" }))
        .with_state(relay.clone());
    Ok(match admin {
        Some(admin) => router.merge(admin::routes(relay, relay_key, admin)),
        None => router,
    })
}

async fn upgrade(State(relay): State<Arc<Relay>>, socket: WebSocketUpgrade) -> Response {
    socket
        .max_message_size(MAX_FRAME)
        .max_frame_size(MAX_FRAME)
        .on_upgrade(move |socket| serve(relay, socket))
}

async fn send_event(socket: &mut WebSocket, event: &RelayEvent) -> bool {
    let Ok(text) = serde_json::to_string(event) else {
        return false;
    };
    socket.send(Message::Text(text.into())).await.is_ok()
}

async fn refuse(socket: &mut WebSocket, reason: Refusal) {
    send_event(socket, &RelayEvent::Error { reason }).await;
    let _ = socket.send(Message::Close(None)).await;
}

async fn serve(relay: Arc<Relay>, mut socket: WebSocket) {
    let Ok(_slot) = relay.slots.clone().try_acquire_owned() else {
        return refuse(&mut socket, Refusal::Full).await;
    };
    let Ok(Some(Ok(Message::Text(text)))) =
        timeout(relay.limits.hello_timeout, socket.recv()).await
    else {
        return refuse(&mut socket, Refusal::BadRequest).await;
    };
    let Ok(request) = serde_json::from_str::<ClientRequest>(&text) else {
        return refuse(&mut socket, Refusal::BadRequest).await;
    };
    if request.version() != PROTOCOL_VERSION {
        return refuse(&mut socket, Refusal::Version).await;
    }
    match request {
        ClientRequest::Register { relay_key, .. } => {
            let outcome = relay.register(&relay_key);
            match outcome {
                Ok((channel, token)) => {
                    send_event(&mut socket, &RelayEvent::Registered { channel, token }).await;
                    let _ = socket.send(Message::Close(None)).await;
                }
                Err(reason) => refuse(&mut socket, reason).await,
            }
        }
        ClientRequest::Revoke {
            relay_key, channel, ..
        } => match relay.revoke(&relay_key, channel) {
            Ok(()) => {
                send_event(&mut socket, &RelayEvent::Revoked).await;
                let _ = socket.send(Message::Close(None)).await;
            }
            Err(reason) => refuse(&mut socket, reason).await,
        },
        ClientRequest::List { relay_key, .. } => match relay.list(&relay_key) {
            Ok(channels) => {
                send_event(&mut socket, &RelayEvent::Channels { channels }).await;
                let _ = socket.send(Message::Close(None)).await;
            }
            Err(reason) => refuse(&mut socket, reason).await,
        },
        ClientRequest::Label {
            relay_key,
            channel,
            label,
            ..
        } => match relay.label(&relay_key, channel, &label) {
            Ok(()) => {
                send_event(&mut socket, &RelayEvent::Labelled).await;
                let _ = socket.send(Message::Close(None)).await;
            }
            Err(reason) => refuse(&mut socket, reason).await,
        },
        ClientRequest::Join {
            role,
            channel,
            token,
            ..
        } => relay.link(socket, role, channel, &token).await,
    }
}

impl Relay {
    fn check_key(&self, key: &Secret) -> Result<(), Refusal> {
        (store::hash(key) == self.key_hash)
            .then_some(())
            .ok_or(Refusal::Refused)
    }

    fn register(&self, key: &Secret) -> Result<(ChannelId, Secret), Refusal> {
        self.check_key(key)?;
        let registered = self.channels.lock().expect("channels lock").register();
        match registered {
            Ok(Some(channel)) => {
                tracing::info!("channel registered");
                Ok(channel)
            }
            Ok(None) => Err(Refusal::Full),
            Err(error) => {
                tracing::error!(%error, "could not save channels");
                Err(Refusal::Refused)
            }
        }
    }

    fn revoke(&self, key: &Secret, channel: ChannelId) -> Result<(), Refusal> {
        self.check_key(key)?;
        self.remove(channel)
    }

    fn list(&self, key: &Secret) -> Result<Vec<ChannelSummary>, Refusal> {
        self.check_key(key)?;
        Ok(self.summaries())
    }

    fn label(&self, key: &Secret, channel: ChannelId, label: &str) -> Result<(), Refusal> {
        self.check_key(key)?;
        self.rename(channel, label)
    }

    fn summaries(&self) -> Vec<ChannelSummary> {
        let channels = self.channels.lock().expect("channels lock");
        let hub = self.hub.lock().expect("hub lock");
        channels
            .list()
            .map(|(channel, details)| {
                let (phone, desktop) = hub.presence(channel);
                ChannelSummary {
                    channel,
                    label: details.label,
                    added: details.added,
                    phone,
                    desktop,
                }
            })
            .collect()
    }

    fn rename(&self, channel: ChannelId, label: &str) -> Result<(), Refusal> {
        let label = label.trim();
        if !valid_label(label) {
            return Err(Refusal::BadRequest);
        }
        match self
            .channels
            .lock()
            .expect("channels lock")
            .label(&channel, label)
        {
            Ok(true) => Ok(()),
            Ok(false) => Err(Refusal::Refused),
            Err(error) => {
                tracing::error!(%error, "could not save the channel's name");
                Err(Refusal::Refused)
            }
        }
    }

    fn remove(&self, channel: ChannelId) -> Result<(), Refusal> {
        let mut channels = self.channels.lock().expect("channels lock");
        channels.revoke(&channel).map_err(|error| {
            tracing::error!(%error, "could not save channels");
            Refusal::Refused
        })?;
        self.hub.lock().expect("hub lock").evict(channel);
        tracing::info!("channel revoked");
        Ok(())
    }

    async fn link(&self, mut socket: WebSocket, role: Role, channel: ChannelId, token: &Secret) {
        let id = self.next_id.fetch_add(1, Ordering::Relaxed);
        let (queue, mut outbound) = mpsc::channel(QUEUE);
        let (close, mut closed) = oneshot::channel();
        let joined = {
            let channels = self.channels.lock().expect("channels lock");
            let allowed = channels.allows(&channel, token);
            if allowed {
                let member = Member { id, queue, close };
                self.hub
                    .lock()
                    .expect("hub lock")
                    .join(channel, role, member);
            }
            allowed
        };
        if !joined {
            tracing::warn!("join refused");
            return refuse(&mut socket, Refusal::Refused).await;
        }
        tracing::info!(?role, connection = id, "joined");

        let (mut sink, mut stream) = socket.split();
        let (heard, mut hearing) = mpsc::channel::<()>(1);

        let read = async {
            let mut tokens = self.limits.frame_burst;
            let mut refilled = Instant::now();
            while let Some(Ok(message)) = stream.next().await {
                let _ = heard.try_send(());
                let elapsed = refilled.elapsed().as_secs_f64();
                refilled = Instant::now();
                tokens = (tokens + elapsed * self.limits.frames_per_second)
                    .min(self.limits.frame_burst)
                    - 1.0;
                if tokens < 0.0 {
                    return Some(Refusal::RateLimited);
                }
                match message {
                    Message::Binary(frame) => self.hub.lock().expect("hub lock").forward(
                        channel,
                        role,
                        id,
                        frame.to_vec(),
                    ),
                    Message::Text(_) => return Some(Refusal::BadRequest),
                    Message::Close(_) => return None,
                    Message::Ping(_) | Message::Pong(_) => {}
                }
            }
            None
        };

        let write = async {
            let mut ping = interval(self.limits.ping_every);
            loop {
                let message = tokio::select! {
                    item = outbound.recv() => match item {
                        Some(Outbound::Frame(frame)) => Message::Binary(frame.into()),
                        Some(Outbound::Event(event)) => match serde_json::to_string(&event) {
                            Ok(text) => Message::Text(text.into()),
                            Err(_) => return,
                        },
                        None => return std::future::pending().await,
                    },
                    _ = ping.tick() => Message::Ping(Default::default()),
                };
                if sink.send(message).await.is_err() {
                    return;
                }
            }
        };

        let silence = async {
            while let Ok(Some(())) = timeout(self.limits.idle_timeout, hearing.recv()).await {}
        };

        let reason = tokio::select! {
            reason = read => reason,
            reason = &mut closed => reason.ok(),
            _ = write => None,
            _ = silence => None,
        };
        self.hub.lock().expect("hub lock").leave(channel, role, id);

        if let Some(reason) = reason {
            let farewell = async {
                if let Ok(text) = serde_json::to_string(&RelayEvent::Error { reason }) {
                    let _ = sink.send(Message::Text(text.into())).await;
                }
                let _ = sink.send(Message::Close(None)).await;
            };
            let _ = timeout(Duration::from_secs(1), farewell).await;
        }
        tracing::info!(?role, connection = id, ?reason, "left");
    }
}
