use std::{
    net::{Ipv4Addr, SocketAddr},
    sync::{Arc, Mutex},
    time::Duration,
};

use futures_util::{SinkExt, StreamExt};
use tether_core::{
    KeyPair, LinkState, Notification, PhoneChannel, PhoneKeys, PublicKey, Responder, Secret, Step,
    generate_phone_keys,
};
use tether_link::{DirectPairing, Extras, Status, Timing, Update, run_direct};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::{TcpListener, TcpStream},
    sync::mpsc,
    task::JoinHandle,
    time::{sleep, timeout},
};
use tokio_tungstenite::{
    MaybeTlsStream, WebSocketStream, connect_async, tungstenite::Message as Frame,
};

const WAIT: Duration = Duration::from_secs(10);
const QUIET: Duration = Duration::from_millis(300);

struct Pc {
    pairing: DirectPairing,
    updates: mpsc::Receiver<Update>,
    task: JoinHandle<std::convert::Infallible>,
}

impl Pc {
    async fn start(pairing: Option<DirectPairing>) -> Self {
        Self::patient(pairing, WAIT).await
    }

    async fn patient(pairing: Option<DirectPairing>, silence: Duration) -> Self {
        let port = pairing.as_ref().map_or(0, |pairing| pairing.port);
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, port))
            .await
            .unwrap();
        let address = listener.local_addr().unwrap();
        let pairing = pairing.unwrap_or_else(|| {
            let mut fresh = DirectPairing::create(address.port()).unwrap();
            fresh.addresses = vec![address];
            fresh
        });
        let (sender, updates) = mpsc::channel(256);
        let task = tokio::spawn(run_direct(
            pairing.clone(),
            Arc::new(listener),
            sender,
            Timing {
                silence,
                ..Timing::default()
            },
            mpsc::channel(1).1,
            Extras::default(),
        ));
        Self {
            pairing,
            updates,
            task,
        }
    }

    fn address(&self) -> SocketAddr {
        self.pairing.addresses[0]
    }

    async fn next(&mut self) -> Update {
        timeout(WAIT, self.updates.recv())
            .await
            .expect("no update")
            .unwrap()
    }

    async fn until(&mut self, wanted: Status) {
        while !matches!(self.next().await, Update::Status(status) if status == wanted) {}
    }

    async fn paired(&mut self) -> PublicKey {
        loop {
            if let Update::DirectPaired(key) = self.next().await {
                return key;
            }
        }
    }

    async fn posted(&mut self) -> String {
        loop {
            if let Update::Posted(notification) = self.next().await {
                return notification.text;
            }
        }
    }

    async fn stays_secured(&mut self) {
        let quiet = timeout(QUIET, async {
            loop {
                match self.updates.recv().await {
                    Some(Update::Status(status)) => return status,
                    Some(_) => {}
                    None => std::future::pending().await,
                }
            }
        })
        .await;
        assert!(quiet.is_err(), "the link changed to {quiet:?}");
    }

    async fn stop(self) -> DirectPairing {
        self.task.abort();
        let pairing = self.pairing.clone();
        drop(self);
        sleep(QUIET).await;
        pairing
    }
}

impl Drop for Pc {
    fn drop(&mut self) {
        self.task.abort();
    }
}

struct Phone {
    channel: Arc<PhoneChannel>,
    socket: WebSocketStream<MaybeTlsStream<TcpStream>>,
    sent: Vec<Vec<u8>>,
}

fn keys() -> (PhoneKeys, PhoneKeys) {
    let keys = generate_phone_keys().unwrap();
    let copy = PhoneKeys {
        private_key: keys.private_key.clone(),
        public_key: keys.public_key.clone(),
    };
    (keys, copy)
}

impl Phone {
    async fn open(code: String, keys: PhoneKeys) -> Self {
        let channel = PhoneChannel::new(code, keys.private_key, keys.public_key).unwrap();
        let (socket, _) = connect_async(channel.addresses().remove(0)).await.unwrap();
        let mut phone = Self {
            channel,
            socket,
            sent: Vec::new(),
        };
        let steps = phone.channel.opened();
        phone.perform(steps).await;
        phone
    }

    async fn connect(code: String, keys: PhoneKeys) -> Self {
        let mut phone = Self::open(code, keys).await;
        assert!(phone.secured().await, "the computer refused the phone");
        phone
    }

    async fn perform(&mut self, steps: Vec<Step>) -> bool {
        let mut secured = false;
        for step in steps {
            match step {
                Step::Send { frame } => {
                    self.sent.push(frame.clone());
                    let _ = self.socket.send(Frame::binary(frame)).await;
                }
                Step::Changed {
                    state: LinkState::Secured,
                } => secured = true,
                Step::Join { .. } | Step::Reconnect => panic!("unexpected step"),
                _ => {}
            }
        }
        secured
    }

    async fn turn(&mut self) -> Option<bool> {
        loop {
            match timeout(WAIT, self.socket.next())
                .await
                .expect("the computer went quiet")
            {
                Some(Ok(Frame::Binary(frame))) => {
                    let steps = self.channel.received_frame(frame.to_vec());
                    if steps.contains(&Step::Reconnect) {
                        return None;
                    }
                    return Some(self.perform(steps).await);
                }
                Some(Ok(Frame::Ping(_) | Frame::Pong(_))) => {}
                _ => return None,
            }
        }
    }

    async fn secured(&mut self) -> bool {
        loop {
            match self.turn().await {
                Some(true) => return true,
                Some(false) => {}
                None => return false,
            }
        }
    }

    async fn notify(&mut self, text: &str) {
        let steps = self.channel.notify(Notification {
            key: "key".into(),
            app: "Example".into(),
            title: "Title".into(),
            text: text.into(),
            time: 1,
        });
        self.perform(steps).await;
        while self.channel.unacknowledged() > 0 {
            assert!(self.turn().await.is_some(), "the computer hung up");
        }
    }

    async fn is_hung_up_on(&mut self) -> bool {
        timeout(WAIT, async {
            while let Some(Ok(_)) = self.socket.next().await {}
        })
        .await
        .is_ok()
    }
}

#[tokio::test]
async fn a_phone_pairs_delivers_and_comes_back_without_a_relay() {
    let mut pc = Pc::start(None).await;
    pc.until(Status::WaitingForPhone).await;
    let code = pc.pairing.code().encode();
    let (first, again) = keys();
    let public = first.public_key.clone();

    let mut phone = Phone::connect(code.clone(), first).await;
    let key = pc.paired().await;
    assert_eq!(key.as_bytes().as_slice(), public);
    pc.until(Status::Secured).await;
    phone.notify("straight to the computer").await;
    assert_eq!(pc.posted().await, "straight to the computer");

    drop(phone);
    pc.until(Status::WaitingForPhone).await;
    let mut saved = pc.stop().await;
    saved.phone = Some(key);

    let mut pc = Pc::start(Some(saved)).await;
    let mut phone = Phone::connect(code, again).await;
    phone.notify("after a restart").await;
    loop {
        match pc.next().await {
            Update::Posted(notification) => {
                assert_eq!(notification.text, "after a restart");
                break;
            }
            Update::DirectPaired(_) => panic!("a known phone was paired again"),
            _ => {}
        }
    }
}

#[tokio::test]
async fn a_second_phone_with_a_copied_code_is_refused_and_the_first_stays() {
    let mut pc = Pc::start(None).await;
    let code = pc.pairing.code().encode();
    let mut phone = Phone::connect(code.clone(), keys().0).await;
    pc.until(Status::Secured).await;

    let mut copy = Phone::open(code, keys().0).await;
    assert!(!copy.secured().await);
    pc.stays_secured().await;
    phone.notify("still mine").await;
    assert_eq!(pc.posted().await, "still mine");
}

#[tokio::test]
async fn only_one_of_two_phones_scanning_at_once_is_paired() {
    let mut pc = Pc::start(None).await;
    let code = pc.pairing.code().encode();
    let (mut a, mut b) = tokio::join!(
        Phone::open(code.clone(), keys().0),
        Phone::open(code, keys().0)
    );
    tokio::join!(a.secured(), b.secured());
    let winner = pc.paired().await;
    pc.until(Status::Secured).await;
    pc.stays_secured().await;
    let hung_up = [
        timeout(QUIET, a.is_hung_up_on()).await.is_ok(),
        timeout(QUIET, b.is_hung_up_on()).await.is_ok(),
    ];
    assert_eq!(hung_up.iter().filter(|gone| **gone).count(), 1);
    assert_eq!(pc.pairing.phone, None);
    assert_ne!(winner.as_bytes(), &[0; 32]);
}

#[tokio::test]
async fn a_wrong_secret_or_computer_key_never_connects() {
    let mut pc = Pc::start(None).await;
    let mut wrong_psk = pc.pairing.code();
    wrong_psk.psk = Secret::generate().unwrap();
    let mut wrong_key = pc.pairing.code();
    wrong_key.desktop_key = *KeyPair::generate().unwrap().public();
    let mut wrong_channel = pc.pairing.code();
    wrong_channel.channel = tether_core::ChannelId::generate().unwrap();

    for code in [wrong_psk, wrong_key, wrong_channel] {
        let mut phone = Phone::open(code.encode(), keys().0).await;
        assert!(!phone.secured().await);
    }
    let mut phone = Phone::connect(pc.pairing.code().encode(), keys().0).await;
    phone.notify("the right code").await;
    assert_eq!(pc.posted().await, "the right code");
}

#[tokio::test]
async fn a_replayed_first_message_never_takes_the_phones_place() {
    let mut pc = Pc::start(None).await;
    let mut phone = Phone::connect(pc.pairing.code().encode(), keys().0).await;
    pc.until(Status::Secured).await;

    let (mut replay, _) = connect_async(format!("ws://{}/", pc.address()))
        .await
        .unwrap();
    for frame in phone.sent.clone() {
        let _ = replay.send(Frame::binary(frame)).await;
    }
    let mut answers = 0;
    while let Ok(Some(Ok(frame))) = timeout(WAIT, replay.next()).await {
        answers += usize::from(frame.is_binary());
    }
    assert!(answers <= 1, "the replay got {answers} answers");
    pc.stays_secured().await;
    phone.notify("still here").await;
    assert_eq!(pc.posted().await, "still here");
}

#[tokio::test]
async fn readable_text_ends_the_connection() {
    let mut pc = Pc::start(None).await;
    let (mut stranger, _) = connect_async(format!("ws://{}/", pc.address()))
        .await
        .unwrap();
    let _ = stranger.send(Frame::text(r#"{"type":"join"}"#)).await;
    assert!(
        timeout(WAIT, async {
            while let Some(Ok(frame)) = stranger.next().await {
                assert!(frame.is_close(), "the stranger got an answer");
            }
        })
        .await
        .is_ok()
    );

    let mut phone = Phone::connect(pc.pairing.code().encode(), keys().0).await;
    pc.until(Status::Secured).await;
    let _ = phone.socket.send(Frame::text("hello")).await;
    assert!(phone.is_hung_up_on().await);
    pc.until(Status::WaitingForPhone).await;
}

#[tokio::test]
async fn silent_strangers_are_limited_and_let_go() {
    let mut pc = Pc::start(None).await;
    let mut strangers = Vec::new();
    for _ in 0..4 {
        strangers.push(TcpStream::connect(pc.address()).await.unwrap());
    }
    sleep(QUIET).await;
    let mut refused = TcpStream::connect(pc.address()).await.unwrap();
    let mut byte = [0; 1];
    let answer = timeout(Duration::from_secs(2), refused.read(&mut byte)).await;
    assert!(matches!(answer, Ok(Ok(0) | Err(_))), "{answer:?}");

    for stranger in &mut strangers {
        let answer = timeout(Duration::from_secs(12), stranger.read(&mut byte)).await;
        assert!(matches!(answer, Ok(Ok(0) | Err(_))), "{answer:?}");
    }
    let mut phone = Phone::connect(pc.pairing.code().encode(), keys().0).await;
    phone.notify("there is room again").await;
    assert_eq!(pc.posted().await, "there is room again");
}

#[tokio::test]
async fn the_phone_that_returns_takes_over_from_its_dead_connection() {
    let mut pc = Pc::start(None).await;
    let code = pc.pairing.code().encode();
    let (first, second) = keys();
    let _dead = Phone::connect(code.clone(), first).await;
    pc.until(Status::Secured).await;

    let mut phone = Phone::connect(code, second).await;
    pc.until(Status::WaitingForPhone).await;
    pc.until(Status::Secured).await;
    phone.notify("from the new connection").await;
    assert_eq!(pc.posted().await, "from the new connection");
}

#[tokio::test]
async fn a_phone_that_vanishes_is_noticed() {
    let mut pc = Pc::patient(None, Duration::from_secs(1)).await;
    let _phone = Phone::connect(pc.pairing.code().encode(), keys().0).await;
    pc.until(Status::Secured).await;
    pc.until(Status::WaitingForPhone).await;
}

type Recording = Arc<Mutex<(Vec<u8>, Vec<u8>)>>;

async fn recorder(to: SocketAddr) -> (SocketAddr, Recording) {
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).await.unwrap();
    let address = listener.local_addr().unwrap();
    let recording = Recording::default();
    let shared = recording.clone();
    tokio::spawn(async move {
        let (phone, _) = listener.accept().await.unwrap();
        let pc = TcpStream::connect(to).await.unwrap();
        let (mut from_phone, mut to_phone) = phone.into_split();
        let (mut from_pc, mut to_pc) = pc.into_split();
        let up = shared.clone();
        tokio::spawn(async move {
            let mut part = [0; 4096];
            while let Ok(length @ 1..) = from_phone.read(&mut part).await {
                up.lock().unwrap().0.extend(&part[..length]);
                to_pc.write_all(&part[..length]).await.unwrap();
            }
        });
        let mut part = [0; 4096];
        while let Ok(length @ 1..) = from_pc.read(&mut part).await {
            shared.lock().unwrap().1.extend(&part[..length]);
            to_phone.write_all(&part[..length]).await.unwrap();
        }
    });
    (address, recording)
}

fn frames(recorded: &[u8]) -> Vec<(u8, Vec<u8>)> {
    let start = recorded
        .windows(4)
        .position(|part| part == b"\r\n\r\n")
        .unwrap()
        + 4;
    let mut rest = &recorded[start..];
    let mut frames = Vec::new();
    while rest.len() >= 2 {
        let kind = rest[0] & 0x0f;
        let masked = rest[1] & 0x80 != 0;
        let (length, mut at) = match rest[1] & 0x7f {
            126 => (usize::from(u16::from_be_bytes([rest[2], rest[3]])), 4),
            127 => panic!("a frame is larger than the protocol allows"),
            length => (usize::from(length), 2),
        };
        let mask = if masked {
            at += 4;
            rest[at - 4..at].to_vec()
        } else {
            vec![0; 4]
        };
        let payload = rest[at..at + length]
            .iter()
            .enumerate()
            .map(|(index, byte)| byte ^ mask[index % 4])
            .collect();
        frames.push((kind, payload));
        rest = &rest[at + length..];
    }
    frames
}

#[tokio::test]
async fn nothing_on_the_wire_is_readable() {
    let mut pc = Pc::start(None).await;
    let (address, recording) = recorder(pc.address()).await;
    let mut code = pc.pairing.code();
    code.addresses = vec![address];
    let (phone_keys, copy) = keys();
    let mut phone = Phone::connect(code.encode(), phone_keys).await;
    phone.notify("tether-secret-phrase").await;
    assert_eq!(pc.posted().await, "tether-secret-phrase");

    let (up, down) = recording.lock().unwrap().clone();
    let (sent, received) = (frames(&up), frames(&down));
    assert!(sent.iter().filter(|(kind, _)| *kind == 2).count() >= 3);
    assert!(received.iter().filter(|(kind, _)| *kind == 2).count() >= 2);
    for (kind, payload) in sent.iter().chain(&received) {
        assert_ne!(*kind, 1, "a readable text frame was sent");
        for hidden in [
            b"tether-secret-phrase".as_slice(),
            b"notification",
            b"hello",
            b"Example",
            code.channel.as_bytes(),
            code.psk.as_bytes(),
            code.desktop_key.as_bytes(),
            &copy.public_key,
        ] {
            assert!(!payload.windows(hidden.len()).any(|part| part == hidden));
        }
    }
    let headers = String::from_utf8_lossy(&up[..up.len().min(600)]).to_string();
    assert!(headers.starts_with("GET / HTTP/1.1"));

    let keys = KeyPair::from_parts(pc.pairing.private_key.clone(), pc.pairing.public_key);
    let first = &sent.iter().find(|(kind, _)| *kind == 2).unwrap().1;
    assert!(
        Responder::accept(&keys, &code.psk, &code.channel, None, first).is_ok(),
        "the recording missed the handshake"
    );
}
