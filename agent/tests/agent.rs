use std::{net::SocketAddr, path::PathBuf, sync::Arc, time::Duration};

use axum::Router;
use futures_util::{SinkExt, StreamExt};
use serde_json::{Value, json};
use tether_agent::{Access, Agent, Publish, Stage, Store, app};
use tether_core::{
    CallEntry, CallKind, DndState, FindState, LinkState, LocationFix, Notification, PhoneChannel,
    Secret, SetupString, Step, generate_phone_keys,
};
use tether_link::Timing;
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

async fn relay(data: &Scratch) -> String {
    let relay_key = Secret::generate().unwrap();
    let router = tether_relay::app(&data.0, &relay_key, tether_relay::Limits::default()).unwrap();
    SetupString {
        relay: format!("ws://{}/", serve(router).await),
        relay_key,
    }
    .encode()
}

fn open(data: &Scratch) -> (Arc<Agent>, mpsc::Receiver<Publish>) {
    let (publications, queued) = mpsc::channel(256);
    let timing = Timing {
        first_retry: Duration::from_millis(50),
        longest_retry: Duration::from_millis(200),
        silence: WAIT,
    };
    let agent = Agent::open(Store::new(&data.0).unwrap(), publications, timing).unwrap();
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
        let (mut socket, _) = connect_async(channel.relay_url()).await.unwrap();
        socket
            .send(Frame::text(channel.join_request()))
            .await
            .unwrap();
        Self {
            channel,
            socket,
            steps: Vec::new(),
        }
    }

    async fn perform(&mut self, steps: Vec<Step>) {
        for step in steps {
            match step {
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
async fn a_setup_string_leads_to_a_device_that_works_both_ways() {
    let (relay_data, data) = (Scratch::new(), Scratch::new());
    let setup = relay(&relay_data).await;
    let (agent, mut queued) = open(&data);
    assert_eq!(agent.overview().stage, Stage::NeedsSetup);
    assert!(agent.set_up("tether-setup:1:nonsense").await.is_err());
    agent.set_up(&setup).await.unwrap();
    assert!(agent.set_up(&setup).await.is_err());

    let discovery = published(&mut queued, "/config").await;
    assert!(discovery.retain);
    let config: Value = serde_json::from_str(&discovery.payload).unwrap();
    for component in ["notification", "call", "ring", "locate", "location", "dnd"] {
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

    agent.command(&format!("{base}/ring/set"), b"start");
    phone.until(Step::Ring { ring: true }).await;
    agent.command(&format!("{base}/dnd/set"), b"ON");
    phone.until(Step::SetDnd { on: true }).await;
    agent.command(&format!("{base}/location/set"), b"locate");
    let request = loop {
        let found = phone.steps.iter().find_map(|step| match step {
            Step::Locate { request } => Some(request.clone()),
            _ => None,
        });
        if let Some(request) = found {
            break request;
        }
        let Some(Ok(Frame::Binary(frame))) = timeout(WAIT, phone.socket.next()).await.unwrap()
        else {
            continue;
        };
        let steps = phone.channel.received_frame(frame.to_vec());
        phone.perform(steps).await;
    };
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
    let setup = relay(&relay_data).await;
    let (agent, _queued) = open(&data);
    agent.set_up(&setup).await.unwrap();
    let before = agent.device();
    drop(agent);
    let (reopened, _queued) = open(&data);
    assert_eq!(reopened.device(), before);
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
async fn the_agent_lists_names_and_removes_other_devices_but_not_itself() {
    let (relay_data, agent_data) = (Scratch::new(), Scratch::new());
    let setup = relay(&relay_data).await;
    let (agent, _queued) = open(&agent_data);
    assert!(agent.devices().await.is_err());
    agent.set_up(&setup).await.unwrap();

    let other = tether_link::Pairing::create(&SetupString::parse(&setup).unwrap())
        .await
        .unwrap();
    agent
        .rename_device(other.channel, "Old laptop")
        .await
        .unwrap();

    let devices = agent.devices().await.unwrap();
    assert_eq!(devices.setup, setup);
    let labels: Vec<_> = devices.channels.iter().map(|c| c.label.as_str()).collect();
    assert_eq!(labels, ["Home Assistant", "Old laptop"]);
    assert_eq!(devices.channels[0].channel, devices.this);

    assert!(agent.remove_device(devices.this).await.is_err());
    agent.remove_device(other.channel).await.unwrap();
    assert_eq!(agent.devices().await.unwrap().channels.len(), 1);
}
