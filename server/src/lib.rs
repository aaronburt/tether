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
use serde::Serialize;
use tether_core::{
    ChannelId, ClientRequest, MAX_FRAME, PROTOCOL_VERSION, Refusal, RelayEvent, Role, Secret,
};
use tokio::{
    sync::{Semaphore, mpsc, oneshot},
    time::{Instant, interval, timeout},
};

pub use admin::{Admin, MIN_ADMIN_PASSWORD};

pub const MAX_LABEL: usize = 40;

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ChannelSummary {
    pub channel: ChannelId,
    pub label: String,
    pub added: u64,
    pub pending: bool,
    pub phone: bool,
    pub desktop: bool,
}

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

fn checked(label: &str) -> Result<&str, Refusal> {
    let label = label.trim();
    let fits = label.chars().count() <= MAX_LABEL && !label.chars().any(char::is_control);
    fits.then_some(label).ok_or(Refusal::BadRequest)
}

struct Shared {
    limits: Limits,
    channels: Mutex<store::Channels>,
    hub: Mutex<Hub>,
    slots: Arc<Semaphore>,
    next_id: AtomicU64,
}

#[derive(Clone)]
pub struct Relay(Arc<Shared>);

impl Relay {
    pub fn open(data_dir: &Path, limits: Limits) -> io::Result<Self> {
        Ok(Self(Arc::new(Shared {
            channels: Mutex::new(store::Channels::open(data_dir)?),
            hub: Mutex::default(),
            slots: Arc::new(Semaphore::new(limits.connections)),
            next_id: AtomicU64::new(0),
            limits,
        })))
    }

    pub fn router(&self, admin: Option<Admin>) -> Router {
        let router = Router::new()
            .route("/", get(upgrade))
            .route("/health", get(|| async { "ok" }))
            .with_state(self.0.clone());
        match admin {
            Some(admin) => router.merge(admin::routes(self.0.clone(), admin)),
            None => router,
        }
    }

    pub fn add(&self, label: &str) -> Result<(ChannelId, Secret), Refusal> {
        self.0.add(label)
    }

    pub fn channels(&self) -> Vec<ChannelSummary> {
        self.0.summaries()
    }

    pub fn rename(&self, channel: ChannelId, label: &str) -> Result<(), Refusal> {
        self.0.rename(channel, label)
    }

    pub fn remove(&self, channel: ChannelId) -> Result<(), Refusal> {
        self.0.remove(channel)
    }
}

async fn upgrade(State(relay): State<Arc<Shared>>, socket: WebSocketUpgrade) -> Response {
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

async fn serve(relay: Arc<Shared>, mut socket: WebSocket) {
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
        ClientRequest::Claim { channel, token, .. } => match relay.claim(channel, &token) {
            Ok(token) => {
                send_event(&mut socket, &RelayEvent::Claimed { token }).await;
                let _ = socket.send(Message::Close(None)).await;
            }
            Err(reason) => refuse(&mut socket, reason).await,
        },
        ClientRequest::Leave { channel, token, .. } => match relay.leave(channel, &token) {
            Ok(()) => {
                send_event(&mut socket, &RelayEvent::Left).await;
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

fn saving_failed(error: io::Error) -> Refusal {
    tracing::error!(%error, "could not save channels");
    Refusal::Refused
}

impl Shared {
    fn add(&self, label: &str) -> Result<(ChannelId, Secret), Refusal> {
        let label = checked(label)?;
        let added = self.channels.lock().expect("channels lock").add(label);
        match added.map_err(saving_failed)? {
            Some(channel) => {
                tracing::info!("channel added");
                Ok(channel)
            }
            None => Err(Refusal::Full),
        }
    }

    fn claim(&self, channel: ChannelId, token: &Secret) -> Result<Secret, Refusal> {
        let mut channels = self.channels.lock().expect("channels lock");
        if !channels.holds(&channel, token) || !channels.pending(&channel) {
            tracing::warn!("claim refused");
            return Err(Refusal::Refused);
        }
        let token = channels.claim(&channel).map_err(saving_failed)?;
        tracing::info!("channel claimed");
        Ok(token)
    }

    fn leave(&self, channel: ChannelId, token: &Secret) -> Result<(), Refusal> {
        {
            let channels = self.channels.lock().expect("channels lock");
            if !channels.contains(&channel) {
                return Ok(());
            }
            if !channels.holds(&channel, token) {
                tracing::warn!("leave refused");
                return Err(Refusal::Refused);
            }
        }
        self.remove(channel)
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
                    pending: details.pending,
                    phone,
                    desktop,
                }
            })
            .collect()
    }

    fn rename(&self, channel: ChannelId, label: &str) -> Result<(), Refusal> {
        let label = checked(label)?;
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
        channels.revoke(&channel).map_err(saving_failed)?;
        self.hub.lock().expect("hub lock").evict(channel);
        tracing::info!("channel removed");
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
