use std::{
    collections::{BTreeSet, HashSet},
    io,
    sync::{Arc, Mutex, MutexGuard},
    time::{SystemTime, UNIX_EPOCH},
};

use serde::Serialize;
use tether_core::{ChannelId, ChannelSummary, DndState, FindState, Refusal, SetupString};
use tether_link::{
    FindCommand, LinkError, Pairing, Status, Timing, Update, describe, label_channel,
    list_channels, revoke_channel, run_service,
};
use tokio::{
    sync::mpsc,
    task::{AbortHandle, JoinSet},
};

use crate::{
    home::{Command, Device, Publish},
    store::{Saved, Store},
};

const SERVICE: &str = "Home Assistant";

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Stage {
    NeedsSetup,
    NeedsPhone { code: String },
    Paired,
}

#[derive(Debug, Clone, Serialize)]
pub struct Shared {
    pub device: String,
    pub connected: bool,
    pub ring: bool,
    pub location: bool,
    pub dnd: bool,
    pub apps: Vec<String>,
    pub calls: usize,
}

#[derive(Debug, Clone)]
pub struct Overview {
    pub stage: Stage,
    pub link: String,
    pub shared: Option<Shared>,
}

#[derive(Debug, Serialize)]
pub struct Devices {
    pub setup: String,
    pub this: ChannelId,
    pub channels: Vec<ChannelSummary>,
}

fn explain(error: LinkError) -> String {
    match error {
        LinkError::Refused(Refusal::BadRequest) => {
            "Your relay did not understand that. Update the relay, then try again.".into()
        }
        other => other.to_string(),
    }
}

#[derive(Default)]
struct Inner {
    saved: Option<Saved>,
    status: Option<Status>,
    task: Option<AbortHandle>,
    find: FindState,
    dnd: DndState,
    apps: BTreeSet<String>,
    calls: HashSet<String>,
    finder: Option<mpsc::Sender<FindCommand>>,
    dnd_control: Option<mpsc::Sender<bool>>,
}

impl Inner {
    fn device(&self) -> Option<Device> {
        self.saved
            .as_ref()
            .map(|saved| Device::new(saved.pairing.channel.as_bytes()))
    }
}

pub struct Agent {
    store: Store,
    publications: mpsc::Sender<Publish>,
    timing: Timing,
    inner: Mutex<Inner>,
}

fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |elapsed| elapsed.as_millis() as u64)
}

fn words(status: Option<&Status>) -> String {
    match status {
        None => String::new(),
        Some(Status::Connecting) => "Connecting to the relay".into(),
        Some(Status::WaitingForPhone) => "Waiting for the phone".into(),
        Some(Status::Secured) => "Connected to the phone".into(),
        Some(Status::Offline { why }) => format!("Offline: {why}"),
        Some(Status::Refused(reason)) => format!("The relay refused: {}", describe(reason)),
    }
}

impl Agent {
    pub fn open(
        store: Store,
        publications: mpsc::Sender<Publish>,
        timing: Timing,
    ) -> io::Result<Arc<Self>> {
        let saved = store.load()?;
        let agent = Arc::new(Self {
            store,
            publications,
            timing,
            inner: Mutex::default(),
        });
        if let Some(saved) = saved {
            let mut inner = agent.inner();
            let pairing = saved.pairing.clone();
            inner.saved = Some(saved);
            agent.start(&mut inner, pairing);
        }
        Ok(agent)
    }

    pub async fn set_up(self: &Arc<Self>, setup: &str) -> Result<(), String> {
        let setup = SetupString::parse(setup)
            .map_err(|_| "That is not a setup string from a Tether relay.".to_string())?;
        if self.inner().saved.is_some() {
            return Err("Home Assistant is already set up. Forget it first.".into());
        }
        let pairing = Pairing::create(&setup)
            .await
            .map_err(|error| error.to_string())?;
        let saved = Saved::new(pairing.clone(), now());
        self.store.save(&saved).map_err(|error| error.to_string())?;
        if let Err(error) = label_channel(&setup, pairing.channel, SERVICE).await {
            tracing::warn!(%error, "could not name this pairing on the relay");
        }
        let mut inner = self.inner();
        inner.saved = Some(saved);
        self.start(&mut inner, pairing);
        Ok(())
    }

    pub async fn devices(&self) -> Result<Devices, String> {
        let pairing = self.pairing()?;
        let setup = pairing.setup();
        Ok(Devices {
            this: pairing.channel,
            channels: list_channels(&setup).await.map_err(explain)?,
            setup: setup.encode(),
        })
    }

    pub async fn rename_device(&self, channel: ChannelId, label: &str) -> Result<(), String> {
        let setup = self.pairing()?.setup();
        label_channel(&setup, channel, label).await.map_err(explain)
    }

    pub async fn remove_device(&self, channel: ChannelId) -> Result<(), String> {
        let pairing = self.pairing()?;
        if channel == pairing.channel {
            return Err("Use Forget this pairing to remove Home Assistant.".into());
        }
        revoke_channel(&pairing.setup(), channel)
            .await
            .map_err(explain)
    }

    fn pairing(&self) -> Result<Pairing, String> {
        self.inner()
            .saved
            .as_ref()
            .map(|saved| saved.pairing.clone())
            .ok_or_else(|| "Set up Home Assistant first.".into())
    }

    pub async fn forget(&self, without_relay: bool) -> Result<(), String> {
        let Some(pairing) = self
            .inner()
            .saved
            .as_ref()
            .map(|saved| saved.pairing.clone())
        else {
            return Ok(());
        };
        if !without_relay {
            pairing.revoke().await.map_err(|error| error.to_string())?;
        }
        let mut inner = self.inner();
        self.store.forget().map_err(|error| error.to_string())?;
        if let Some(task) = inner.task.take() {
            task.abort();
        }
        if let Some(device) = inner.device() {
            self.publish([device.removal()]);
        }
        *inner = Inner::default();
        Ok(())
    }

    pub fn overview(&self) -> Overview {
        let inner = self.inner();
        let stage = match inner.saved.as_ref().map(|saved| &saved.pairing) {
            None => Stage::NeedsSetup,
            Some(pairing) if pairing.phone.is_none() => Stage::NeedsPhone {
                code: pairing.code().encode(),
            },
            Some(_) => Stage::Paired,
        };
        let shared = inner
            .device()
            .filter(|_| stage == Stage::Paired)
            .map(|device| Shared {
                device: device.identifier(),
                connected: inner.status == Some(Status::Secured),
                ring: inner.find.ring,
                location: inner.find.location,
                dnd: inner.dnd.available,
                apps: inner.apps.iter().cloned().collect(),
                calls: inner.calls.len(),
            });
        Overview {
            shared,
            stage,
            link: words(inner.status.as_ref()),
        }
    }

    pub fn device(&self) -> Option<Device> {
        self.inner().device()
    }

    pub fn announce(&self) {
        let inner = self.inner();
        let Some(device) = inner.device() else {
            return;
        };
        let connected = inner.status == Some(Status::Secured);
        self.publish([
            device.discovery(),
            Device::agent(true),
            device.phone(connected),
        ]);
        self.publish(device.find(inner.find));
        self.publish(device.dnd(inner.dnd));
    }

    pub fn command(&self, topic: &str, payload: &[u8]) {
        let inner = self.inner();
        let Some(command) = inner
            .device()
            .and_then(|device| device.command(topic, payload))
        else {
            return;
        };
        match command {
            Command::Ring(ring) => {
                if let Some(finder) = &inner.finder {
                    let _ = finder.try_send(FindCommand::Ring(ring));
                }
            }
            Command::Locate => {
                if let Some(finder) = &inner.finder {
                    let _ = finder.try_send(FindCommand::Locate);
                }
            }
            Command::Dnd(on) => {
                if let Some(control) = &inner.dnd_control {
                    let _ = control.try_send(on);
                }
            }
        }
    }

    fn inner(&self) -> MutexGuard<'_, Inner> {
        self.inner
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    fn publish(&self, publications: impl IntoIterator<Item = Publish>) {
        for publication in publications {
            if self.publications.try_send(publication).is_err() {
                tracing::error!("too many messages are waiting for MQTT; one was lost");
            }
        }
    }

    fn start(self: &Arc<Self>, inner: &mut Inner, pairing: Pairing) {
        let agent = self.clone();
        let channel = pairing.channel;
        let timing = self.timing.clone();
        let task = tokio::spawn(async move {
            let (sender, mut updates) = mpsc::channel(256);
            let mut link = JoinSet::new();
            link.spawn(async move { run_service(SERVICE, pairing, sender, timing).await });
            while let Some(update) = updates.recv().await {
                let mut inner = agent.inner();
                if inner
                    .saved
                    .as_ref()
                    .is_some_and(|saved| saved.pairing.channel == channel)
                {
                    agent.apply(&mut inner, update);
                }
            }
        });
        inner.task = Some(task.abort_handle());
        if let Some(device) = inner.device() {
            self.publish([device.discovery(), Device::agent(true), device.phone(false)]);
        }
    }

    fn apply(&self, inner: &mut Inner, update: Update) {
        let Some(device) = inner.device() else {
            return;
        };
        match update {
            Update::Status(status) => {
                let connected = status == Status::Secured;
                if !connected {
                    inner.finder = None;
                    inner.dnd_control = None;
                }
                self.publish([device.phone(connected)]);
                inner.status = Some(status);
            }
            Update::Paired(pairing) => {
                if let Some(saved) = &mut inner.saved {
                    saved.pairing = *pairing;
                    self.persist(saved);
                }
            }
            Update::Finder(finder) => inner.finder = Some(finder),
            Update::DndControl(control) => inner.dnd_control = Some(control),
            Update::Find(find) => {
                inner.find = find;
                self.publish(device.find(find));
            }
            Update::Dnd(dnd) => {
                inner.dnd = dnd;
                self.publish(device.dnd(dnd));
            }
            Update::Location(Some(fix)) => self.publish([device.location(fix)]),
            Update::Posted(notification) => {
                inner.apps.insert(notification.app.clone());
                self.publish([device.posted(&notification)]);
            }
            Update::Removed { key } => self.publish([device.removed(&key)]),
            Update::Call(call) => {
                inner.calls.insert(call.key.clone());
                if let Some(saved) = &mut inner.saved
                    && saved.is_new_call(&call.key, u64::try_from(call.time).unwrap_or(0))
                {
                    self.persist(saved);
                    self.publish([device.call(&call)]);
                }
            }
            _ => {}
        }
    }

    fn persist(&self, saved: &Saved) {
        if let Err(error) = self.store.save(saved) {
            tracing::error!(%error, "could not save the pairing");
        }
    }
}
