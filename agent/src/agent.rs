use std::{
    collections::{BTreeSet, HashSet},
    io,
    sync::{Arc, Mutex, MutexGuard},
    time::{Duration, SystemTime, UNIX_EPOCH},
};

use serde::Serialize;
use tether_core::{DndState, FindState, PhoneStatus, Refusal, SetupKey};
use tether_link::{FindCommand, LinkError, Pairing, Status, Timing, Update, describe, run_service};
use tokio::{
    sync::{Notify, mpsc},
    task::{AbortHandle, JoinSet},
    time::{Instant, sleep_until},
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

fn explain(error: LinkError) -> String {
    match error {
        LinkError::Refused(Refusal::Refused) => {
            "The relay did not accept that key. Each key works once, so make a new one.".into()
        }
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
    phone_status: Option<PhoneStatus>,
    apps: BTreeSet<String>,
    calls: HashSet<String>,
    finder: Option<mpsc::Sender<FindCommand>>,
    dnd_control: Option<mpsc::Sender<bool>>,
    pulled: Option<Instant>,
}

impl Inner {
    fn device(&self) -> Option<Device> {
        self.saved
            .as_ref()
            .map(|saved| Device::new(saved.pairing.channel.as_bytes()))
    }

    fn next_pull(&self, minute: Duration) -> Option<Instant> {
        let saved = self.saved.as_ref().filter(|saved| saved.auto_location)?;
        if self.finder.is_none() || !self.find.location {
            return None;
        }
        Some(self.pulled.map_or_else(Instant::now, |pulled| {
            pulled + minute * saved.location_minutes
        }))
    }

    fn locate(&self) {
        if let Some(finder) = &self.finder {
            let _ = finder.try_send(FindCommand::Locate);
        }
    }
}

pub struct Agent {
    store: Store,
    publications: mpsc::Sender<Publish>,
    timing: Timing,
    minute: Duration,
    rescheduled: Notify,
    inner: Mutex<Inner>,
}

fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |elapsed| elapsed.as_millis() as u64)
}

async fn at(deadline: Option<Instant>) {
    match deadline {
        Some(deadline) => sleep_until(deadline).await,
        None => std::future::pending().await,
    }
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
        minute: Duration,
    ) -> io::Result<Arc<Self>> {
        let saved = store.load()?;
        let agent = Arc::new(Self {
            store,
            publications,
            timing,
            minute,
            rescheduled: Notify::new(),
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

    pub async fn set_up(self: &Arc<Self>, code: &str) -> Result<(), String> {
        let key = SetupKey::parse(code)
            .map_err(|_| "That is not a setup key from a Tether relay.".to_string())?;
        if self.inner().saved.is_some() {
            return Err("Home Assistant is already set up. Forget it first.".into());
        }
        let pairing = Pairing::create(&key).await.map_err(explain)?;
        let saved = Saved::new(pairing.clone(), now());
        self.store.save(&saved).map_err(|error| error.to_string())?;
        let mut inner = self.inner();
        inner.saved = Some(saved);
        self.start(&mut inner, pairing);
        Ok(())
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
            pairing.leave().await.map_err(explain)?;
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
        let mut inner = self.inner();
        inner.pulled = None;
        self.rescheduled.notify_one();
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
        if let Some(status) = &inner.phone_status {
            self.publish(device.battery(status));
        }
        self.publish_auto_location(&inner);
    }

    pub fn command(&self, topic: &str, payload: &[u8]) {
        let mut inner = self.inner();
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
            Command::Locate => inner.locate(),
            Command::AutoLocate(on) => {
                if let Some(saved) = &mut inner.saved {
                    saved.auto_location = on;
                    self.persist(saved);
                }
                inner.pulled = None;
                self.publish_auto_location(&inner);
                self.rescheduled.notify_one();
            }
            Command::LocationMinutes(minutes) => {
                if let Some(saved) = &mut inner.saved {
                    saved.location_minutes = minutes;
                    self.persist(saved);
                }
                self.publish_auto_location(&inner);
                self.rescheduled.notify_one();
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

    fn pull_when_due(&self) {
        let mut inner = self.inner();
        if inner
            .next_pull(self.minute)
            .is_some_and(|due| due <= Instant::now())
        {
            inner.pulled = Some(Instant::now());
            inner.locate();
        }
    }

    fn publish_auto_location(&self, inner: &Inner) {
        if let (Some(device), Some(saved)) = (inner.device(), &inner.saved) {
            self.publish(device.auto_location(saved.auto_location, saved.location_minutes));
        }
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
            loop {
                let due = agent.inner().next_pull(agent.minute);
                let update = tokio::select! {
                    update = updates.recv() => update,
                    () = agent.rescheduled.notified() => continue,
                    () = at(due) => {
                        agent.pull_when_due();
                        continue;
                    }
                };
                let Some(update) = update else {
                    break;
                };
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
        self.publish_auto_location(inner);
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
            Update::PhoneStatus(status) => {
                self.publish(device.battery(&status));
                inner.phone_status = Some(status);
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
