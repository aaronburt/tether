use std::{
    path::PathBuf,
    sync::{Arc, Mutex},
    time::Duration,
};

use futures_util::{SinkExt, StreamExt};
use tether_core::{
    KeyPair, LinkState, Message, Notification, PhoneChannel, Refusal, Secret, SetupString, Step,
    generate_phone_keys,
};
use tether_link::{LinkError, Pairing, Status, TestPhone, Timing, Update, run};
use tether_relay::{Limits, app};
use tokio::{
    io::copy_bidirectional,
    net::{TcpListener, TcpStream},
    sync::mpsc,
    task::{AbortHandle, JoinHandle},
    time::timeout,
};
use tokio_tungstenite::{
    MaybeTlsStream, WebSocketStream, connect_async, tungstenite::Message as Frame,
};

const WAIT: Duration = Duration::from_secs(10);
const PATIENCE: Duration = Duration::from_secs(5);

struct Network {
    setup: SetupString,
    live: Arc<Mutex<Vec<AbortHandle>>>,
    data: PathBuf,
}

impl Network {
    async fn start() -> Self {
        let name: String = Secret::generate().unwrap().as_bytes()[..8]
            .iter()
            .map(|byte| format!("{byte:02x}"))
            .collect();
        let data = std::env::temp_dir().join(format!("tether-link-{name}"));
        let relay_key = Secret::generate().unwrap();
        let router = app(&data, &relay_key, Limits::default()).unwrap();
        let relay = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let relay_address = relay.local_addr().unwrap();
        tokio::spawn(async move { axum::serve(relay, router).await.unwrap() });

        let front = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = format!("ws://{}/", front.local_addr().unwrap());
        let live: Arc<Mutex<Vec<AbortHandle>>> = Arc::default();
        let connections = live.clone();
        tokio::spawn(async move {
            loop {
                let (mut client, _) = front.accept().await.unwrap();
                let pipe = tokio::spawn(async move {
                    let mut server = TcpStream::connect(relay_address).await.unwrap();
                    let _ = copy_bidirectional(&mut client, &mut server).await;
                });
                connections.lock().unwrap().push(pipe.abort_handle());
            }
        });
        Self {
            setup: SetupString {
                relay: url,
                relay_key,
            },
            live,
            data,
        }
    }

    fn cut(&self) {
        for pipe in self.live.lock().unwrap().drain(..) {
            pipe.abort();
        }
    }
}

impl Drop for Network {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.data);
    }
}

struct Running {
    updates: mpsc::Receiver<Update>,
    task: JoinHandle<std::convert::Infallible>,
}

impl Running {
    fn start(pairing: Pairing) -> Self {
        let (sender, updates) = mpsc::channel(256);
        let timing = Timing {
            first_retry: Duration::from_millis(50),
            longest_retry: Duration::from_millis(200),
            silence: WAIT,
        };
        Self {
            updates,
            task: tokio::spawn(run(pairing, sender, timing)),
        }
    }

    async fn next(&mut self) -> Update {
        timeout(WAIT, self.updates.recv())
            .await
            .expect("no update")
            .unwrap()
    }

    async fn until(&mut self, wanted: Status) {
        loop {
            if matches!(self.next().await, Update::Status(status) if status == wanted) {
                return;
            }
        }
    }

    async fn paired(&mut self) -> Pairing {
        loop {
            if let Update::Paired(pairing) = self.next().await {
                return *pairing;
            }
        }
    }

    async fn posted(&mut self) -> Notification {
        loop {
            match self.next().await {
                Update::Posted(notification) => return notification,
                Update::Removed { key } => panic!("unexpected removal of {key}"),
                _ => {}
            }
        }
    }
}

impl Drop for Running {
    fn drop(&mut self) {
        self.task.abort();
    }
}

fn notification(text: &str) -> Notification {
    Notification {
        key: "0|com.example|1".into(),
        app: "Example".into(),
        title: "Title".into(),
        text: text.into(),
        time: 1,
    }
}

async fn deliver(phone: &mut TestPhone, message: &Message) {
    phone.send(message).await.unwrap();
    assert_eq!(&phone.acknowledged().await.unwrap(), message.id());
}

#[tokio::test]
async fn two_desktops_each_receive_their_own_notifications() {
    let network = Network::start().await;
    let a = Pairing::create(&network.setup).await.unwrap();
    let b = Pairing::create(&network.setup).await.unwrap();
    assert_ne!(a.channel, b.channel);
    assert_ne!(a.public_key, b.public_key);

    let mut desktop_a = Running::start(a.clone());
    let mut desktop_b = Running::start(b.clone());
    let (keys_a, keys_b) = (KeyPair::generate().unwrap(), KeyPair::generate().unwrap());
    let mut phone_a = TestPhone::connect(&a.code(), &keys_a, PATIENCE)
        .await
        .unwrap();
    let mut phone_b = TestPhone::connect(&b.code(), &keys_b, PATIENCE)
        .await
        .unwrap();
    assert_eq!(desktop_a.paired().await.phone, Some(*keys_a.public()));
    assert_eq!(desktop_b.paired().await.phone, Some(*keys_b.public()));

    for (phone, desktop, text) in [
        (&mut phone_a, &mut desktop_a, "for a"),
        (&mut phone_b, &mut desktop_b, "for b"),
    ] {
        let message = Message::notification_posted(notification(text)).unwrap();
        deliver(phone, &message).await;
        assert_eq!(desktop.posted().await, notification(text));
        let removal = Message::notification_removed("0|com.example|1".into()).unwrap();
        deliver(phone, &removal).await;
        assert!(matches!(desktop.next().await, Update::Removed { .. }));
    }
}

#[tokio::test]
async fn the_link_recovers_and_a_resent_message_is_shown_once() {
    let network = Network::start().await;
    let pairing = Pairing::create(&network.setup).await.unwrap();
    let mut desktop = Running::start(pairing.clone());
    let keys = KeyPair::generate().unwrap();
    let mut phone = TestPhone::connect(&pairing.code(), &keys, PATIENCE)
        .await
        .unwrap();
    let first = Message::notification_posted(notification("first")).unwrap();
    deliver(&mut phone, &first).await;
    assert_eq!(desktop.posted().await.text, "first");

    network.cut();
    desktop.until(Status::Connecting).await;
    desktop.until(Status::WaitingForPhone).await;

    let mut phone = TestPhone::connect(&pairing.code(), &keys, PATIENCE)
        .await
        .unwrap();
    deliver(&mut phone, &first).await;
    let second = Message::notification_posted(notification("second")).unwrap();
    deliver(&mut phone, &second).await;
    assert_eq!(desktop.posted().await.text, "second");
}

#[tokio::test]
async fn a_second_phone_with_a_copied_code_gets_no_answer() {
    let network = Network::start().await;
    let pairing = Pairing::create(&network.setup).await.unwrap();
    let mut desktop = Running::start(pairing.clone());
    let keys = KeyPair::generate().unwrap();
    let phone = TestPhone::connect(&pairing.code(), &keys, PATIENCE)
        .await
        .unwrap();
    let saved = desktop.paired().await;
    drop(phone);
    drop(desktop);

    let _desktop = Running::start(saved);
    let copy = TestPhone::connect(
        &pairing.code(),
        &KeyPair::generate().unwrap(),
        Duration::from_secs(1),
    )
    .await;
    assert!(matches!(copy, Err(LinkError::Network(_))));

    let mut real = TestPhone::connect(&pairing.code(), &keys, PATIENCE)
        .await
        .unwrap();
    let message = Message::notification_posted(notification("still mine")).unwrap();
    deliver(&mut real, &message).await;
}

#[tokio::test]
async fn unpairing_revokes_the_channel() {
    let network = Network::start().await;
    let pairing = Pairing::create(&network.setup).await.unwrap();
    let mut desktop = Running::start(pairing.clone());
    desktop.until(Status::WaitingForPhone).await;
    pairing.revoke().await.unwrap();
    desktop.until(Status::Refused(Refusal::Refused)).await;
}

#[tokio::test]
async fn a_wrong_setup_key_cannot_pair() {
    let network = Network::start().await;
    let setup = SetupString {
        relay: network.setup.relay.clone(),
        relay_key: Secret::generate().unwrap(),
    };
    assert!(matches!(
        Pairing::create(&setup).await,
        Err(LinkError::Refused(Refusal::Refused))
    ));
}

#[tokio::test]
async fn a_secure_address_fails_cleanly_against_a_plain_server() {
    let network = Network::start().await;
    let setup = SetupString {
        relay: network.setup.relay.replace("ws://", "wss://"),
        relay_key: network.setup.relay_key.clone(),
    };
    assert!(matches!(
        Pairing::create(&setup).await,
        Err(LinkError::Network(_))
    ));
}

struct Handset {
    socket: WebSocketStream<MaybeTlsStream<TcpStream>>,
    channel: Arc<PhoneChannel>,
}

impl Handset {
    async fn connect(channel: Arc<PhoneChannel>) -> Self {
        let (mut socket, _) = connect_async(channel.relay_url()).await.unwrap();
        socket
            .send(Frame::text(channel.join_request()))
            .await
            .unwrap();
        let mut handset = Self { socket, channel };
        loop {
            if handset.turn().await.contains(&Step::Changed {
                state: LinkState::Secured,
            }) {
                assert!(handset.turn().await.is_empty());
                return handset;
            }
        }
    }

    async fn perform(&mut self, steps: &[Step]) {
        for step in steps {
            match step {
                Step::Send { frame } => self
                    .socket
                    .send(Frame::binary(frame.clone()))
                    .await
                    .unwrap(),
                Step::Changed { .. } => {}
                Step::Reconnect => panic!("asked to reconnect"),
            }
        }
    }

    async fn turn(&mut self) -> Vec<Step> {
        let steps = match timeout(WAIT, self.socket.next())
            .await
            .expect("relay went quiet")
            .unwrap()
            .unwrap()
        {
            Frame::Text(text) => self.channel.received_text(text.to_string()),
            Frame::Binary(frame) => self.channel.received_frame(frame.to_vec()),
            _ => Vec::new(),
        };
        self.perform(&steps).await;
        steps
    }

    async fn settle(&mut self) {
        while self.channel.unacknowledged() > 0 {
            self.turn().await;
        }
    }
}

fn channel_for(pairing: &Pairing) -> Arc<PhoneChannel> {
    let keys = generate_phone_keys().unwrap();
    PhoneChannel::new(pairing.code().encode(), keys.private_key, keys.public_key).unwrap()
}

#[tokio::test]
async fn the_phone_app_logic_delivers_to_the_desktop() {
    let network = Network::start().await;
    let pairing = Pairing::create(&network.setup).await.unwrap();
    let mut desktop = Running::start(pairing.clone());
    let channel = channel_for(&pairing);
    assert!(channel.notify(notification("before connecting")).is_empty());

    let mut handset = Handset::connect(channel.clone()).await;
    for text in ["", "emoji 🙂 ქართული 中文", "third"] {
        let steps = channel.notify(notification(text));
        handset.perform(&steps).await;
        handset.settle().await;
        assert_eq!(desktop.posted().await.text, text);
    }
    let steps = channel.remove("0|com.example|1".into());
    handset.perform(&steps).await;
    handset.settle().await;
    assert!(matches!(desktop.next().await, Update::Removed { .. }));
}

#[tokio::test]
async fn the_phone_resends_what_was_never_acknowledged() {
    let network = Network::start().await;
    let pairing = Pairing::create(&network.setup).await.unwrap();
    let mut desktop = Running::start(pairing.clone());
    let channel = channel_for(&pairing);
    let handset = Handset::connect(channel.clone()).await;

    let lost = channel.notify(notification("lost on the way"));
    assert_eq!(lost.len(), 1);
    assert_eq!(channel.unacknowledged(), 1);
    drop(handset);

    let mut handset = Handset::connect(channel.clone()).await;
    handset.settle().await;
    assert_eq!(desktop.posted().await.text, "lost on the way");
}
