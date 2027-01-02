use std::{net::SocketAddr, path::PathBuf, sync::Arc, time::Duration};

use axum::Router;
use futures_util::{SinkExt, StreamExt};
use serde_json::{Value, json};
use tether_agent::{Access, Agent, Publish, Stage, Store, app};
use tether_core::{
    CallEntry, CallKind, DndState, FindState, LinkState, LocationFix, Notification, PhoneChannel,
    PhoneNetwork, PhoneStatus, PowerState, Secret, SetupKey, Step, generate_phone_keys,
};
use tether_link::Timing;
use tether_relay::{Limits, Relay};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::{TcpListener, TcpStream},
    sync::mpsc,
    time::timeout,
};
use tokio_tungstenite::{
    MaybeTlsStream, WebSocketStream, connect_async, tungstenite::Message as Frame,
};

const WAIT: Duration = Duration::from_secs(10);
const SHORT_MINUTE: Duration = Duration::from_millis(100);

struct Scratch(PathBuf);

impl Scratch {
    fn new() -> Self {
        let name: String = Secret::generate().unwrap().as_bytes()[..8]
            .iter()
            .map(|byte| format!("{byte:02x}"))
            .collect();
        Self(std::env::temp_dir().join(format!("tether-agent-{name}")))
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

async fn serve(router: Router) -> SocketAddr {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    tokio::spawn(async move {
        axum::serve(
            listener,
            router.into_make_service_with_connect_info::<SocketAddr>(),
        )
        .await
        .unwrap();
    });
    address
}

async fn relay(data: &Scratch) -> Host {
    let relay = Relay::open(&data.0, Limits::default()).unwrap();
    let url = format!("ws://{}/", serve(relay.router(None)).await);
    Host { relay, url }
}

struct Host {
    relay: Relay,
    url: String,
}

impl Host {
    fn key(&self) -> String {
        let (channel, token) = self.relay.add("Home Assistant").unwrap();
        SetupKey {
            relay: self.url.clone(),
            channel,
            token,
        }
        .encode()
    }
}

fn open(data: &Scratch) -> (Arc<Agent>, mpsc::Receiver<Publish>) {
    let (publications, queued) = mpsc::channel(256);
    let timing = Timing {
        first_retry: Duration::from_millis(50),
        longest_retry: Duration::from_millis(200),
        silence: WAIT,
    };
    let store = Store::new(&data.0).unwrap();
    let agent = Agent::open(store, publications, timing, SHORT_MINUTE).unwrap();
    (agent, queued)
}

struct Phone {
    channel: Arc<PhoneChannel>,
    socket: WebSocketStream<MaybeTlsStream<TcpStream>>,
    steps: Vec<Step>,
}

impl Phone {
    async fn connect(code: String) -> Self {
        let keys = generate_phone_keys().unwrap();
        let channel = PhoneChannel::new(code, keys.private_key, keys.public_key).unwrap();
        let (socket, _) = connect_async(channel.addresses().remove(0)).await.unwrap();
        let opening = channel.opened();
        let mut phone = Self {
            channel,
            socket,
            steps: Vec::new(),
        };
        phone.perform(opening).await;
        phone
    }

    async fn perform(&mut self, steps: Vec<Step>) {
        for step in steps {
            match step {
                Step::Join { request } => self.socket.send(Frame::text(request)).await.unwrap(),
                Step::Send { frame } => self.socket.send(Frame::binary(frame)).await.unwrap(),
                other => self.steps.push(other),
            }
        }
    }

    async fn until(&mut self, wanted: Step) {
        while !self.steps.contains(&wanted) {
            let message = timeout(WAIT, self.socket.next())
                .await
                .expect("the agent went quiet")
                .unwrap()
                .unwrap();
            let steps = match message {
                Frame::Text(text) => self.channel.received_text(text.to_string()),
                Frame::Binary(frame) => self.channel.received_frame(frame.to_vec()),
                _ => Vec::new(),
            };
            self.perform(steps).await;
        }
        self.steps.retain(|step| step != &wanted);
    }

    async fn locate_request(&mut self, patience: Duration) -> Option<String> {
        let deadline = tokio::time::Instant::now() + patience;
        loop {
            let found = self
                .steps
                .iter()
                .position(|step| matches!(step, Step::Locate { .. }));
            if let Some(found) = found
                && let Step::Locate { request } = self.steps.remove(found)
            {
                return Some(request);
            }
            let message = tokio::time::timeout_at(deadline, self.socket.next())
                .await
                .ok()?
                .unwrap()
                .unwrap();
            if let Frame::Binary(frame) = message {
                let steps = self.channel.received_frame(frame.to_vec());
                self.perform(steps).await;
            }
        }
    }
}

async fn published(queued: &mut mpsc::Receiver<Publish>, suffix: &str) -> Publish {
    loop {
        let publication = timeout(WAIT, queued.recv())
            .await
            .unwrap_or_else(|_| panic!("nothing on {suffix}"))
            .unwrap();
        if publication.topic.ends_with(suffix) {
            return publication;
        }
    }
}

async fn event(queued: &mut mpsc::Receiver<Publish>, suffix: &str) -> Value {
    let publication = published(queued, suffix).await;
    assert!(!publication.retain, "an event must not be retained");
    serde_json::from_str(&publication.payload).unwrap()
}

fn call(key: &str, time: i64) -> CallEntry {
    CallEntry {
        key: key.into(),
        number: "100".into(),
        name: "Sam".into(),
        kind: CallKind::Missed,
        time,
        duration: 0,
    }
}

#[tokio::test]
async fn a_setup_key_leads_to_a_device_that_works_both_ways() {
    let (relay_data, data) = (Scratch::new(), Scratch::new());
    let key = relay(&relay_data).await.key();
    let (agent, mut queued) = open(&data);
    assert_eq!(agent.overview().stage, Stage::NeedsSetup);
    assert!(agent.set_up("tether-key:1:nonsense").await.is_err());
    agent.set_up(&key).await.unwrap();
    assert!(agent.set_up(&key).await.is_err());

    let discovery = published(&mut queued, "/config").await;
    assert!(discovery.retain);
    let config: Value = serde_json::from_str(&discovery.payload).unwrap();
    for component in [
        "notification",
        "call",
        "battery",
        "charging",
        "ringer",
        "locate",
        "location",
        "auto_location",
        "location_interval",
        "dnd",
    ] {
        assert!(
            config["cmps"][component]["unique_id"].is_string(),
            "{component}"
        );
    }
    let base = config["cmps"]["notification"]["state_topic"]
        .as_str()
        .unwrap()
        .trim_end_matches("/notification")
        .to_owned();

    let Stage::NeedsPhone { code } = agent.overview().stage else {
        panic!("no pairing code");
    };
    let mut phone = Phone::connect(code).await;
    phone
        .until(Step::Named {
            name: "Home Assistant".into(),
        })
        .await;
    phone
        .until(Step::Changed {
            state: LinkState::Secured,
        })
        .await;

    let steps = phone.channel.set_find(FindState {
        ring: true,
        ringing: false,
        location: true,
    });
    phone.perform(steps).await;
    let steps = phone.channel.set_dnd(DndState {
        available: true,
        on: false,
        can_turn_off: true,
    });
    phone.perform(steps).await;
    assert_eq!(
        published(&mut queued, "/dnd/available").await.payload,
        "online"
    );
    assert_eq!(agent.overview().stage, Stage::Paired);

    let notification = Notification {
        key: "0|com.example|1".into(),
        app: "Example".into(),
        title: "Title".into(),
        text: "Hello".into(),
        time: 7,
    };
    let steps = phone.channel.notify(notification);
    phone.perform(steps).await;
    assert_eq!(
        event(&mut queued, "/notification").await,
        json!({"event_type": "posted", "key": "0|com.example|1", "app": "Example", "title": "Title", "text": "Hello", "time": 7})
    );

    let later = i64::MAX / 2;
    let steps = phone
        .channel
        .set_calls(vec![call("new", later), call("old", 1)]);
    phone.perform(steps).await;
    let heard = event(&mut queued, "/call").await;
    assert_eq!(heard["event_type"], "missed");
    assert_eq!(heard["time"], later);

    assert_eq!(config["cmps"]["ringer"]["p"], "switch");
    for button in ["ring", "stop"] {
        assert_eq!(config["cmps"][button], json!({ "p": "button" }), "{button}");
    }

    agent.command(&format!("{base}/ring/set"), b"start");
    phone.until(Step::Ring { ring: true }).await;
    for ringing in [true, false] {
        let steps = phone.channel.set_find(FindState {
            ring: true,
            ringing,
            location: true,
        });
        phone.perform(steps).await;
        let wanted = if ringing { "ON" } else { "OFF" };
        while published(&mut queued, "/ring/state").await.payload != wanted {}
    }
    agent.command(&format!("{base}/ring/set"), b"stop");
    phone.until(Step::Ring { ring: false }).await;
    agent.command(&format!("{base}/dnd/set"), b"ON");
    phone.until(Step::SetDnd { on: true }).await;
    agent.command(&format!("{base}/location/set"), b"locate");
    let request = phone.locate_request(WAIT).await.expect("no locate");
    let steps = phone.channel.located(
        request,
        Some(LocationFix {
            latitude_e7: 515_000_000,
            longitude_e7: -1_250_000,
            accuracy: 12,
            time: 9,
        }),
    );
    phone.perform(steps).await;
    assert_eq!(
        event(&mut queued, "/location").await,
        json!({"latitude": 51.5, "longitude": -0.125, "gps_accuracy": 12, "time": 9})
    );

    let shared = agent.overview().shared.unwrap();
    assert_eq!(
        base,
        format!("tether/{}", &shared.device["tether_".len()..])
    );
    assert!(shared.connected && shared.ring && shared.location && shared.dnd);
    assert_eq!(shared.apps, ["Example"]);
    assert_eq!(shared.calls, 2);

    drop(phone);
    assert_eq!(published(&mut queued, "/phone").await.payload, "offline");
    assert!(!agent.overview().shared.unwrap().connected);

    agent.forget(false).await.unwrap();
    let removal = published(&mut queued, "/config").await;
    assert_eq!(removal.payload, "");
    assert_eq!(agent.overview().stage, Stage::NeedsSetup);
    assert!(!data.0.join("agent.json").exists());
}

#[tokio::test]
async fn a_saved_pairing_returns_after_a_restart() {
    let (relay_data, data) = (Scratch::new(), Scratch::new());
    let key = relay(&relay_data).await.key();
    let (agent, _queued) = open(&data);
    agent.set_up(&key).await.unwrap();
    let before = agent.device();
    drop(agent);
    let (reopened, _queued) = open(&data);
    assert_eq!(reopened.device(), before);
}

async fn battery(queued: &mut mpsc::Receiver<Publish>) -> [String; 2] {
    let level = published(queued, "/battery/level").await;
    let charging = published(queued, "/battery/charging").await;
    assert!(level.retain && charging.retain);
    [level.payload, charging.payload]
}

#[tokio::test]
async fn the_battery_reaches_home_assistant_and_outlasts_the_link() {
    let (relay_data, data) = (Scratch::new(), Scratch::new());
    let key = relay(&relay_data).await.key();
    let (agent, mut queued) = open(&data);
    agent.set_up(&key).await.unwrap();
    let Stage::NeedsPhone { code } = agent.overview().stage else {
        panic!("no pairing code");
    };
    agent.announce();
    while let Ok(publication) = queued.try_recv() {
        assert!(!publication.topic.contains("/battery/"));
    }

    let mut phone = Phone::connect(code).await;
    phone
        .until(Step::Named {
            name: "Home Assistant".into(),
        })
        .await;
    phone
        .until(Step::Changed {
            state: LinkState::Secured,
        })
        .await;
    for (level, power, wanted) in [
        (Some(64), PowerState::OnBattery, ["64", "OFF"]),
        (Some(64), PowerState::Charging, ["64", "ON"]),
        (Some(100), PowerState::Full, ["100", "ON"]),
        (Some(80), PowerState::NotCharging, ["80", "OFF"]),
        (None, PowerState::Unknown, ["None", "None"]),
        (Some(0), PowerState::Charging, ["0", "ON"]),
    ] {
        let steps = phone.channel.set_phone_status(PhoneStatus {
            name: "Private name".into(),
            battery: level,
            power,
            network: PhoneNetwork::Wifi,
        });
        phone.perform(steps).await;
        assert_eq!(battery(&mut queued).await, wanted);
    }

    drop(phone);
    while published(&mut queued, "/phone").await.payload != "offline" {}
    agent.announce();
    assert_eq!(battery(&mut queued).await, ["0", "ON"]);
}

async fn status(address: SocketAddr, request: String) -> u16 {
    let mut stream = TcpStream::connect(address).await.unwrap();
    stream.write_all(request.as_bytes()).await.unwrap();
    let mut reply = vec![0; 12];
    stream.read_exact(&mut reply).await.unwrap();
    String::from_utf8_lossy(&reply)[9..].parse().unwrap()
}

fn get(host: &str) -> String {
    format!("GET /state HTTP/1.1\r\nHost: {host}\r\nConnection: close\r\n\r\n")
}

fn forget(extra: &str) -> String {
    let body = r#"{"without_relay":true}"#;
    format!(
        "POST /forget HTTP/1.1\r\nHost: localhost\r\n{extra}Content-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    )
}

#[tokio::test]
async fn auto_location_asks_on_a_schedule_only_while_switched_on() {
    let (relay_data, data) = (Scratch::new(), Scratch::new());
    let key = relay(&relay_data).await.key();
    let (agent, mut queued) = open(&data);
    agent.set_up(&key).await.unwrap();
    assert_eq!(
        published(&mut queued, "/auto_location/state").await.payload,
        "OFF"
    );
    let interval = published(&mut queued, "/location_interval/state").await;
    assert_eq!(interval.payload, "15");
    let base = interval
        .topic
        .trim_end_matches("/location_interval/state")
        .to_owned();
    let Stage::NeedsPhone { code } = agent.overview().stage else {
        panic!("no pairing code");
    };
    let mut phone = Phone::connect(code).await;
    phone
        .until(Step::Named {
            name: "Home Assistant".into(),
        })
        .await;
    phone
        .until(Step::Changed {
            state: LinkState::Secured,
        })
        .await;
    let steps = phone.channel.set_find(FindState {
        ring: false,
        ringing: false,
        location: true,
    });
    phone.perform(steps).await;
    published(&mut queued, "/location/available").await;
    assert_eq!(phone.locate_request(SHORT_MINUTE * 5).await, None);

    agent.command(&format!("{base}/location_interval/set"), b"0");
    agent.command(&format!("{base}/location_interval/set"), b"soon");
    agent.command(&format!("{base}/location_interval/set"), b"3");
    assert_eq!(
        published(&mut queued, "/location_interval/state")
            .await
            .payload,
        "3"
    );
    agent.command(&format!("{base}/auto_location/set"), b"ON");
    assert_eq!(
        published(&mut queued, "/auto_location/state").await.payload,
        "ON"
    );
    let started = tokio::time::Instant::now();
    for _ in 0..2 {
        let request = phone.locate_request(WAIT).await.expect("no locate");
        let steps = phone.channel.located(
            request,
            Some(LocationFix {
                latitude_e7: 515_000_000,
                longitude_e7: -1_250_000,
                accuracy: 12,
                time: 9,
            }),
        );
        phone.perform(steps).await;
        assert_eq!(event(&mut queued, "/location").await["latitude"], 51.5);
    }
    assert!(started.elapsed() >= SHORT_MINUTE * 2);

    agent.command(&format!("{base}/auto_location/set"), b"OFF");
    while phone.locate_request(SHORT_MINUTE).await.is_some() {}
    assert_eq!(phone.locate_request(SHORT_MINUTE * 8).await, None);

    agent.command(&format!("{base}/auto_location/set"), b"ON");
    phone.locate_request(WAIT).await.expect("no locate");
    let steps = phone.channel.set_find(FindState {
        ring: false,
        ringing: false,
        location: false,
    });
    phone.perform(steps).await;
    while published(&mut queued, "/location/available").await.payload != "offline" {}
    while phone.locate_request(SHORT_MINUTE).await.is_some() {}
    assert_eq!(phone.locate_request(SHORT_MINUTE * 8).await, None);

    drop(agent);
    let (again, mut queued) = open(&data);
    assert_eq!(
        published(&mut queued, "/auto_location/state").await.payload,
        "ON"
    );
    assert_eq!(
        published(&mut queued, "/location_interval/state")
            .await
            .payload,
        "3"
    );
    again.forget(false).await.unwrap();
}

#[tokio::test]
async fn the_setup_page_is_closed_to_strangers() {
    let data = Scratch::new();
    let (agent, _queued) = open(&data);

    let local = serve(app(agent.clone(), Access::LocalOnly)).await;
    assert_eq!(status(local, get("localhost:8099")).await, 200);
    assert_eq!(status(local, get("rebound.example")).await, 403);
    assert_eq!(status(local, forget("")).await, 403);
    assert_eq!(status(local, forget("x-tether: 1\r\n")).await, 204);

    let ingress = serve(app(agent, Access::Ingress)).await;
    assert_eq!(status(ingress, get("localhost")).await, 403);
}

#[tokio::test]
async fn a_used_setup_key_is_refused_and_forgetting_leaves_the_relay() {
    let (relay_data, data, second) = (Scratch::new(), Scratch::new(), Scratch::new());
    let host = relay(&relay_data).await;
    let key = host.key();
    let (agent, _queued) = open(&data);
    agent.set_up(&key).await.unwrap();

    let (late, _queued) = open(&second);
    let refusal = late.set_up(&key).await.unwrap_err();
    assert!(refusal.contains("Each key works once"), "{refusal}");
    assert_eq!(late.overview().stage, Stage::NeedsSetup);

    agent.forget(false).await.unwrap();
    assert!(host.relay.channels().is_empty());
}
