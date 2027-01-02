mod network;

use std::{sync::Arc, time::Duration};

use futures_util::{SinkExt, StreamExt};
use tether_core::{
    CALL_CONTROL, CALLS, CLIPBOARD, COLORS, CallAction, CallEntry, CallKind, CallState,
    ClientRequest, ClipboardState, DND, DndState, FindState, ICONS, IncomingCall, Initiator,
    KeyPair, LOCATION, LinkState, LocationFix, MAX_SCREEN_CHUNK, Message, Notification,
    NotificationRef, PHONE_SOUND, PHONE_STATUS, PHOTO_CHUNK, PHOTO_WINDOW, PROTOCOL_VERSION,
    PhoneChannel, PhoneNetwork, PhoneStatus, Photo, PowerState, Refusal, RelayEvent, ReplyResult,
    Role, SCREEN, SCREEN_CONTROL, SCREEN_SOUND, SCREEN_VIDEO, SHARE_TEXT, ScreenControl,
    ScreenFrameChunk, ScreenKey, ScreenState, ScreenStatus, ScreenVideoChunk, Secret, SetupKey,
    Step, generate_phone_keys,
};
use tether_link::{
    ClipboardCommand, ClipboardUpdate, Extras, FindCommand, LinkError, Pairing, PhotoCommand,
    PhotoUpdate, ReplyCommand, ScreenCommand, Status, TestPhone, Timing, Update, run, run_service,
    run_with_extras,
};
use tokio::{net::TcpStream, sync::mpsc, task::JoinHandle, time::timeout};
use tokio_tungstenite::{
    MaybeTlsStream, WebSocketStream, connect_async, tungstenite::Message as Frame,
};

use network::Network;

const WAIT: Duration = Duration::from_secs(10);
const PATIENCE: Duration = Duration::from_secs(5);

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

    async fn call(&mut self) -> CallEntry {
        loop {
            if let Update::Call(entry) = self.next().await {
                return entry;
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
async fn pc_measures_relay_round_trip_without_a_phone_and_after_reconnect() {
    let network = Network::start().await;
    let pairing = Pairing::create(&network.key()).await.unwrap();
    let mut desktop = Running::start(pairing);
    desktop.until(Status::WaitingForPhone).await;
    assert!(matches!(desktop.next().await, Update::RelayLatency(elapsed) if elapsed < WAIT));
    network.cut();
    desktop.until(Status::WaitingForPhone).await;
    assert!(matches!(desktop.next().await, Update::RelayLatency(elapsed) if elapsed < WAIT));
}

#[tokio::test]
async fn two_desktops_each_receive_their_own_notifications() {
    let network = Network::start().await;
    let a = Pairing::create(&network.key()).await.unwrap();
    let b = Pairing::create(&network.key()).await.unwrap();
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
    let pairing = Pairing::create(&network.key()).await.unwrap();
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
    let pairing = Pairing::create(&network.key()).await.unwrap();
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
async fn unpairing_leaves_only_its_own_channel() {
    let network = Network::start().await;
    let pairing = Pairing::create(&network.key()).await.unwrap();
    let other = Pairing::create(&network.key()).await.unwrap();
    let mut desktop = Running::start(pairing.clone());
    desktop.until(Status::WaitingForPhone).await;
    pairing.leave().await.unwrap();
    desktop.until(Status::Refused(Refusal::Refused)).await;
    pairing.leave().await.unwrap();
    let left = network.relay.channels();
    assert_eq!((left.len(), left[0].channel), (1, other.channel));
}

#[tokio::test]
async fn a_setup_key_pairs_only_once() {
    let network = Network::start().await;
    let key = network.key();
    let pairing = Pairing::create(&key).await.unwrap();
    assert_ne!(pairing.token, key.token);

    let wrong = SetupKey {
        token: Secret::generate().unwrap(),
        ..network.key()
    };
    for refused in [&key, &wrong] {
        assert!(matches!(
            Pairing::create(refused).await,
            Err(LinkError::Refused(Refusal::Refused))
        ));
    }
}

#[tokio::test]
async fn a_secure_address_fails_cleanly_against_a_plain_server() {
    let network = Network::start().await;
    let key = network.key();
    let secure = SetupKey {
        relay: key.relay.replace("ws://", "wss://"),
        ..key
    };
    assert!(matches!(
        Pairing::create(&secure).await,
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
                let welcomed = loop {
                    let steps = handset.turn().await;
                    if !steps.is_empty() {
                        break steps;
                    }
                };
                assert!(
                    welcomed.len() == 5
                        && welcomed
                            .iter()
                            .all(|step| matches!(step, Step::Send { .. }))
                );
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
                Step::Changed { .. }
                | Step::Dismiss { .. }
                | Step::PullNotifications { .. }
                | Step::Reply { .. }
                | Step::Ring { .. }
                | Step::Locate { .. }
                | Step::MediaControl { .. }
                | Step::MediaSeek { .. }
                | Step::SetMediaVolume { .. }
                | Step::SetDnd { .. }
                | Step::CallControl { .. }
                | Step::StartScreen
                | Step::StopScreen
                | Step::ScreenSeen { .. }
                | Step::RefreshScreen
                | Step::ScreenControl { .. }
                | Step::ShowText { .. }
                | Step::TextDelivered { .. }
                | Step::PullPhotos { .. }
                | Step::ReadPhoto { .. }
                | Step::ReadFile { .. }
                | Step::FileSent { .. }
                | Step::CreateFile { .. }
                | Step::WriteFile { .. }
                | Step::FinishFile { .. }
                | Step::DropFile { .. }
                | Step::SetClipboard { .. }
                | Step::Named { .. } => {}
                Step::Reconnect => panic!("asked to reconnect"),
            }
        }
    }

    async fn turn(&mut self) -> Vec<Step> {
        let incoming = loop {
            let frame = timeout(WAIT, self.socket.next())
                .await
                .expect("relay went quiet")
                .unwrap()
                .unwrap();
            if !matches!(frame, Frame::Ping(_) | Frame::Pong(_)) {
                break frame;
            }
        };
        let steps = match incoming {
            Frame::Text(text) => self.channel.received_text(text.to_string()),
            Frame::Binary(frame) => self.channel.received_frame(frame.to_vec()),
            _ => Vec::new(),
        };
        self.perform(&steps).await;
        steps
    }

    async fn next_pull(&mut self) -> String {
        loop {
            if let [Step::PullNotifications { request }] = self.turn().await.as_slice() {
                return request.clone();
            }
        }
    }

    async fn answer_pull(&mut self, notifications: Option<Vec<Notification>>) {
        let request = self.next_pull().await;
        let steps = self.channel.active_notifications(request, notifications);
        self.perform(&steps).await;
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
async fn clear_all_reaches_the_phone_in_order_and_expires_on_disconnect() {
    let network = Network::start().await;
    let pairing = Pairing::create(&network.key()).await.unwrap();
    let mut desktop = Running::start(pairing.clone());
    let mut handset = Handset::connect(channel_for(&pairing)).await;
    let sender = loop {
        if let Update::Dismissals(sender) = desktop.next().await {
            break sender;
        }
    };
    desktop.until(Status::Secured).await;
    handset.answer_pull(None).await;
    let items: Vec<_> = (0..200)
        .map(|time| NotificationRef {
            key: format!("key-{time}"),
            time,
        })
        .collect();
    sender.send(items.clone()).await.unwrap();
    let mut received = Vec::new();
    while received.len() < items.len() {
        let steps = handset.turn().await;
        let [Step::Dismiss { items }] = steps.as_slice() else {
            panic!("expected a dismissal, got {steps:?}");
        };
        received.extend_from_slice(items);
    }
    assert_eq!(received, items);
    assert!(matches!(desktop.next().await, Update::Cleared(cleared) if cleared == items));
    drop(handset);
    desktop.until(Status::WaitingForPhone).await;
    assert!(sender.is_closed());
}

#[tokio::test]
async fn desktop_pulls_on_connect_and_reload_and_accounts_for_an_empty_phone() {
    let network = Network::start().await;
    let pairing = Pairing::create(&network.key()).await.unwrap();
    let (sender, updates) = mpsc::channel(64);
    let (refresh, requests) = mpsc::channel(1);
    let mut desktop = Running {
        updates,
        task: tokio::spawn(tether_link::run_with_notification_refresh(
            pairing.clone(),
            sender,
            Timing::default(),
            requests,
        )),
    };
    let mut handset = Handset::connect(channel_for(&pairing)).await;

    let dismissals = loop {
        if let Update::Dismissals(sender) = desktop.next().await {
            break sender;
        }
    };
    desktop.until(Status::Secured).await;
    let initial = notification("already on Android");
    handset.answer_pull(Some(vec![initial.clone()])).await;
    assert!(
        matches!(desktop.next().await, Update::ActiveNotifications(items) if items == [initial.clone()])
    );

    refresh.send(()).await.unwrap();
    assert!(matches!(desktop.next().await, Update::SyncStarted));
    let request = handset.next_pull().await;
    let cleared = NotificationRef {
        key: initial.key.clone(),
        time: initial.time,
    };
    dismissals.send(vec![cleared.clone()]).await.unwrap();
    assert!(
        matches!(handset.turn().await.as_slice(), [Step::Dismiss { items }] if items.as_slice() == std::slice::from_ref(&cleared))
    );
    assert!(matches!(desktop.next().await, Update::Cleared(items) if items == [cleared]));

    let replacement = Notification {
        text: "new notification with the same key".into(),
        time: initial.time + 1,
        ..initial.clone()
    };
    let steps = handset
        .channel
        .active_notifications(request, Some(vec![initial, replacement.clone()]));
    handset.perform(&steps).await;
    assert!(
        matches!(desktop.next().await, Update::ActiveNotifications(items) if items == [replacement])
    );

    refresh.send(()).await.unwrap();
    assert!(matches!(desktop.next().await, Update::SyncStarted));
    handset.answer_pull(None).await;
    assert!(matches!(desktop.next().await, Update::SyncUnavailable));
    let live = notification("arrived while Android had no snapshot");
    let steps = handset.channel.notify(live.clone());
    handset.perform(&steps).await;
    assert!(matches!(desktop.next().await, Update::Posted(item) if item == live));

    refresh.send(()).await.unwrap();
    assert!(matches!(desktop.next().await, Update::SyncStarted));
    handset.answer_pull(Some(vec![])).await;
    assert!(matches!(desktop.next().await, Update::ActiveNotifications(items) if items.is_empty()));
}

#[tokio::test]
async fn the_phone_app_logic_delivers_to_the_desktop() {
    let network = Network::start().await;
    let pairing = Pairing::create(&network.key()).await.unwrap();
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
    let pairing = Pairing::create(&network.key()).await.unwrap();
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

fn call_entry(key: &str, number: &str, name: &str, kind: CallKind) -> CallEntry {
    CallEntry {
        key: key.into(),
        number: number.into(),
        name: name.into(),
        kind,
        time: 1_700_000_000_000,
        duration: 42,
    }
}

struct RawPhone {
    socket: WebSocketStream<MaybeTlsStream<TcpStream>>,
    session: tether_core::Session,
}

impl RawPhone {
    async fn connect(pairing: &Pairing, keys: &KeyPair, features: Vec<String>) -> (Self, Message) {
        let code = pairing.code();
        let request = ClientRequest::Join {
            version: PROTOCOL_VERSION,
            role: Role::Phone,
            channel: code.channel,
            token: code.token.clone(),
        };
        let (mut socket, _) = connect_async(&code.relay).await.unwrap();
        socket
            .send(Frame::text(serde_json::to_string(&request).unwrap()))
            .await
            .unwrap();
        loop {
            if let Frame::Text(text) = timeout(WAIT, socket.next())
                .await
                .unwrap()
                .unwrap()
                .unwrap()
            {
                match serde_json::from_str::<RelayEvent>(&text).unwrap() {
                    RelayEvent::Joined {
                        peer_present: true, ..
                    }
                    | RelayEvent::Peer { present: true } => break,
                    _ => {}
                }
            }
        }
        let (initiator, first) =
            Initiator::start(keys, &code.desktop_key, &code.psk, &code.channel).unwrap();
        socket.send(Frame::binary(first)).await.unwrap();
        let reply = loop {
            if let Frame::Binary(frame) = timeout(WAIT, socket.next())
                .await
                .unwrap()
                .unwrap()
                .unwrap()
            {
                break frame;
            }
        };
        let mut session = initiator.finish(&reply).unwrap();
        let hello = Message::hello(features).unwrap();
        socket
            .send(Frame::binary(session.send(&hello).unwrap()))
            .await
            .unwrap();
        let welcome = loop {
            if let Frame::Binary(frame) = timeout(WAIT, socket.next())
                .await
                .unwrap()
                .unwrap()
                .unwrap()
            {
                break session.receive(&frame).unwrap();
            }
        };
        (Self { socket, session }, welcome)
    }

    async fn send(&mut self, message: &Message) {
        let sealed = self.session.send(message).unwrap();
        self.socket.send(Frame::binary(sealed)).await.unwrap();
    }

    async fn receive(&mut self) -> Message {
        loop {
            if let Frame::Binary(frame) = timeout(WAIT, self.socket.next())
                .await
                .unwrap()
                .unwrap()
                .unwrap()
            {
                break self.session.receive(&frame).unwrap();
            }
        }
    }

    async fn deliver(&mut self, message: &Message) {
        self.send(message).await;
        let ack = self.receive().await;
        assert!(matches!(ack, Message::Ack { of, .. } if of == *message.id()));
    }
}

#[tokio::test]
async fn the_phone_app_logic_negotiates_calls_and_delivers_them() {
    let network = Network::start().await;
    let pairing = Pairing::create(&network.key()).await.unwrap();
    let mut desktop = Running::start(pairing.clone());
    let channel = channel_for(&pairing);
    let mut handset = Handset::connect(channel.clone()).await;

    handset.answer_pull(None).await;
    let entry = call_entry("1", "555-0199", "Alex", CallKind::Missed);
    let steps = channel.set_calls(vec![entry.clone()]);
    assert_eq!(steps.len(), 1);
    handset.perform(&steps).await;
    assert_eq!(desktop.call().await, entry);
    assert!(handset.turn().await.is_empty());
}

#[tokio::test]
async fn desktop_negotiates_mutual_features_and_dedupes_resent_calls() {
    let network = Network::start().await;
    let pairing = Pairing::create(&network.key()).await.unwrap();
    let mut desktop = Running::start(pairing.clone());
    let keys = KeyPair::generate().unwrap();

    let (mut phone, welcome) = RawPhone::connect(
        &pairing,
        &keys,
        vec!["notifications".into(), ICONS.into(), CALLS.into()],
    )
    .await;
    assert!(
        matches!(welcome, Message::Welcome { features, .. } if features == vec![ICONS.to_string(), CALLS.to_string()])
    );

    let first_entry = call_entry("10", "555-0101", "Pat", CallKind::Incoming);
    let first = Message::call_logged(first_entry.clone()).unwrap();
    phone.deliver(&first).await;
    assert_eq!(desktop.call().await, first_entry);
    drop(phone);

    let (mut phone, welcome) =
        RawPhone::connect(&pairing, &keys, vec!["notifications".into(), CALLS.into()]).await;
    assert!(
        matches!(welcome, Message::Welcome { features, .. } if features == vec![CALLS.to_string()])
    );

    phone.deliver(&first).await;
    let second_entry = call_entry("11", "555-0102", "", CallKind::Outgoing);
    let second = Message::call_logged(second_entry.clone()).unwrap();
    phone.deliver(&second).await;
    assert_eq!(desktop.call().await, second_entry);
}

#[tokio::test]
async fn a_later_hello_adds_features_and_keeps_the_earlier_ones() {
    let network = Network::start().await;
    let pairing = Pairing::create(&network.key()).await.unwrap();
    let mut desktop = Running::start(pairing.clone());
    let keys = KeyPair::generate().unwrap();
    let (mut phone, welcome) = RawPhone::connect(&pairing, &keys, vec![CALLS.into()]).await;
    assert!(matches!(welcome, Message::Welcome { features, .. } if features == [CALLS]));

    let later = Message::hello(vec![DND.into(), CALLS.into(), "unknown".into()]).unwrap();
    phone.send(&later).await;
    let welcome = phone.receive().await;
    assert!(matches!(welcome, Message::Welcome { features, .. } if features == [DND]));

    phone.send(&later).await;
    let entry = call_entry("1", "555-0101", "Pat", CallKind::Incoming);
    phone
        .deliver(&Message::call_logged(entry.clone()).unwrap())
        .await;
    assert_eq!(desktop.call().await, entry);

    let state = DndState {
        available: true,
        on: false,
        can_turn_off: false,
    };
    phone.send(&Message::dnd_state(state).unwrap()).await;
    loop {
        if let Update::Dnd(received) = desktop.next().await {
            assert_eq!(received, state);
            break;
        }
    }
}

#[tokio::test]
async fn features_from_a_later_hello_do_not_carry_over_to_the_next_connection() {
    let network = Network::start().await;
    let pairing = Pairing::create(&network.key()).await.unwrap();
    let mut desktop = Running::start(pairing.clone());
    let keys = KeyPair::generate().unwrap();
    let state = DndState {
        available: true,
        on: true,
        can_turn_off: true,
    };
    let (mut phone, _) = RawPhone::connect(&pairing, &keys, vec![CALLS.into()]).await;
    phone.send(&Message::hello(vec![DND.into()]).unwrap()).await;
    assert!(matches!(phone.receive().await, Message::Welcome { .. }));
    drop(phone);

    let (mut phone, _) = RawPhone::connect(&pairing, &keys, vec![CALLS.into()]).await;
    phone.send(&Message::dnd_state(state).unwrap()).await;
    let entry = call_entry("1", "555-0101", "Pat", CallKind::Incoming);
    phone
        .deliver(&Message::call_logged(entry.clone()).unwrap())
        .await;
    loop {
        match desktop.next().await {
            Update::Dnd(state) => panic!("not agreed on this connection: {state:?}"),
            Update::Call(received) => {
                assert_eq!(received, entry);
                break;
            }
            _ => {}
        }
    }
}

#[tokio::test]
async fn desktop_negotiates_colors_and_reports_them() {
    let network = Network::start().await;
    let pairing = Pairing::create(&network.key()).await.unwrap();
    let mut desktop = Running::start(pairing.clone());
    let keys = KeyPair::generate().unwrap();

    let (mut phone, welcome) = RawPhone::connect(&pairing, &keys, vec![COLORS.into()]).await;
    assert!(
        matches!(welcome, Message::Welcome { features, .. } if features == vec![COLORS.to_string()])
    );

    let colors = vec![0x0012_3456, 0x00ab_cdef];
    phone
        .deliver(&Message::phone_colors(colors.clone()).unwrap())
        .await;
    loop {
        if let Update::Colors(received) = desktop.next().await {
            assert_eq!(received, colors);
            break;
        }
    }
}

#[tokio::test]
async fn desktop_only_reports_negotiated_phone_status_and_does_not_ack_it() {
    let network = Network::start().await;
    let pairing = Pairing::create(&network.key()).await.unwrap();
    let mut desktop = Running::start(pairing.clone());
    let keys = KeyPair::generate().unwrap();
    let reading = PhoneStatus {
        name: "Example phone".into(),
        battery: Some(0),
        power: PowerState::Charging,
        network: PhoneNetwork::Mobile,
    };
    let message = Message::phone_status(reading.clone()).unwrap();
    for negotiated in [false, true] {
        let mut offered = vec![COLORS.to_string()];
        if negotiated {
            offered.push(PHONE_STATUS.into());
        }
        let (mut phone, welcome) = RawPhone::connect(&pairing, &keys, offered.clone()).await;
        assert!(matches!(welcome, Message::Welcome { features, .. } if features == offered));
        let frame = phone.session.send(&message).unwrap();
        phone.socket.send(Frame::binary(frame)).await.unwrap();
        phone
            .deliver(&Message::phone_colors(vec![1]).unwrap())
            .await;
        let mut seen = Vec::new();
        loop {
            match desktop.next().await {
                Update::PhoneStatus(status) => seen.push(status),
                Update::Colors(_) => break,
                _ => {}
            }
        }
        if negotiated {
            assert_eq!(seen, std::slice::from_ref(&reading));
        } else {
            assert!(seen.is_empty());
        }
    }
}

#[tokio::test]
async fn a_service_gets_the_phone_status_but_not_media() {
    let network = Network::start().await;
    let pairing = Pairing::create(&network.key()).await.unwrap();
    let (sender, updates) = mpsc::channel(16);
    let mut service = Running {
        updates,
        task: tokio::spawn(run_service(
            "Agent",
            pairing.clone(),
            sender,
            Timing::default(),
        )),
    };
    let keys = KeyPair::generate().unwrap();
    let offered = [CALLS, PHONE_STATUS, tether_core::MEDIA].map(String::from);
    let (mut phone, welcome) = RawPhone::connect(&pairing, &keys, offered.to_vec()).await;
    assert!(matches!(welcome, Message::Welcome { features, .. }
        if features == [CALLS, PHONE_STATUS, "name:Agent"]));
    let reading = PhoneStatus {
        name: "Example phone".into(),
        battery: Some(64),
        power: PowerState::OnBattery,
        network: PhoneNetwork::Wifi,
    };
    let message = Message::phone_status(reading.clone()).unwrap();
    let frame = phone.session.send(&message).unwrap();
    phone.socket.send(Frame::binary(frame)).await.unwrap();
    loop {
        if let Update::PhoneStatus(status) = service.next().await {
            assert_eq!(status, reading);
            break;
        }
    }
}

#[tokio::test]
async fn a_desktop_rings_and_locates_the_phone() {
    let network = Network::start().await;
    let pairing = Pairing::create(&network.key()).await.unwrap();
    let mut desktop = Running::start(pairing.clone());
    let channel = channel_for(&pairing);
    channel.set_find(FindState {
        ring: true,
        ringing: false,
        location: true,
    });
    let mut handset = Handset::connect(channel.clone()).await;
    let finder = loop {
        if let Update::Finder(finder) = desktop.next().await {
            break finder;
        }
    };
    loop {
        if let Update::Find(state) = desktop.next().await {
            assert!(state.ring && state.location && !state.ringing);
            break;
        }
    }
    handset.answer_pull(None).await;

    finder.send(FindCommand::Ring(true)).await.unwrap();
    while handset.turn().await != vec![Step::Ring { ring: true }] {}
    let steps = channel.set_find(FindState {
        ring: true,
        ringing: true,
        location: true,
    });
    handset.perform(&steps).await;
    loop {
        if let Update::Find(state) = desktop.next().await {
            assert!(state.ringing);
            break;
        }
    }

    finder.send(FindCommand::Locate).await.unwrap();
    let request = loop {
        if let [Step::Locate { request }] = handset.turn().await.as_slice() {
            break request.clone();
        }
    };
    let fix = LocationFix {
        latitude_e7: 515_000_000,
        longitude_e7: -1_200_000,
        accuracy: 25,
        time: 1_700_000_000_000,
    };
    let steps = channel.located(request, Some(fix));
    handset.perform(&steps).await;
    loop {
        if let Update::Location(received) = desktop.next().await {
            assert_eq!(received, Some(fix));
            break;
        }
    }
}

#[tokio::test]
async fn an_unasked_location_is_ignored_and_an_older_phone_gets_no_commands() {
    let network = Network::start().await;
    let pairing = Pairing::create(&network.key()).await.unwrap();
    let mut desktop = Running::start(pairing.clone());
    let keys = KeyPair::generate().unwrap();
    let (mut phone, welcome) = RawPhone::connect(&pairing, &keys, vec![LOCATION.into()]).await;
    assert!(
        matches!(welcome, Message::Welcome { features, .. } if features == vec![LOCATION.to_string()])
    );

    let request = Message::phone_locate().unwrap();
    let fix = LocationFix {
        latitude_e7: 1,
        longitude_e7: 2,
        accuracy: 3,
        time: 4,
    };
    let unasked = Message::phone_location(request.id().clone(), Some(fix)).unwrap();
    let sealed = phone.session.send(&unasked).unwrap();
    phone.socket.send(Frame::binary(sealed)).await.unwrap();
    let state = FindState {
        ring: true,
        ringing: true,
        location: true,
    };
    let found = Message::phone_find(state).unwrap();
    let sealed = phone.session.send(&found).unwrap();
    phone.socket.send(Frame::binary(sealed)).await.unwrap();
    loop {
        match desktop.next().await {
            Update::Location(_) => panic!("accepted a location nobody asked for"),
            Update::Find(state) => {
                assert!(!state.ring && !state.ringing && state.location);
                break;
            }
            _ => {}
        }
    }
}

#[tokio::test]
async fn unsolicited_media_is_ignored_without_acknowledgement() {
    let network = Network::start().await;
    let pairing = Pairing::create(&network.key()).await.unwrap();
    let mut desktop = Running::start(pairing.clone());
    let keys = KeyPair::generate().unwrap();
    let (mut phone, welcome) = RawPhone::connect(&pairing, &keys, vec![COLORS.into()]).await;
    assert!(
        matches!(welcome, Message::Welcome { features, .. } if features == vec![COLORS.to_string()])
    );
    let message = Message::media_state(Some(tether_core::MediaState {
        session: 1,
        app: "Player".into(),
        title: "Track".into(),
        artist: String::new(),
        playing: true,
        artwork: None,
        actions: vec![tether_core::MediaAction::Pause],
    }))
    .unwrap();
    let volume = Message::media_volume(Some(tether_core::MediaVolume {
        session: 1,
        level: 6,
        max: 15,
    }))
    .unwrap();
    let progress = Message::media_progress(Some(tether_core::MediaProgress {
        session: 1,
        position: 0,
        duration: Some(1),
        live: false,
        rate: 0,
        can_seek: true,
    }))
    .unwrap();
    let cover = Message::media_cover(1, None).unwrap();
    for message in [message, volume, progress, cover] {
        let frame = phone.session.send(&message).unwrap();
        phone.socket.send(Frame::binary(frame)).await.unwrap();
    }
    phone
        .deliver(&Message::phone_colors(vec![1]).unwrap())
        .await;
    loop {
        match desktop.next().await {
            Update::Media(_)
            | Update::MediaControl(_)
            | Update::Volume(_)
            | Update::VolumeControl(_)
            | Update::MediaProgress(_)
            | Update::MediaCover(_)
            | Update::MediaSeek(_) => panic!("accepted unnegotiated media"),
            Update::Colors(_) => break,
            _ => {}
        }
    }
}

#[tokio::test]
async fn media_controls_follow_the_active_player_and_clear_on_stop() {
    use tether_core::{MediaAction, MediaState};
    let network = Network::start().await;
    let pairing = Pairing::create(&network.key()).await.unwrap();
    let mut desktop = Running::start(pairing.clone());
    let channel = channel_for(&pairing);
    let mut handset = Handset::connect(channel.clone()).await;
    handset.answer_pull(None).await;
    let sender = loop {
        if let Update::MediaControl(sender) = desktop.next().await {
            break sender;
        }
    };
    let player = MediaState {
        session: 7,
        app: "Player".into(),
        title: "Track".into(),
        artist: "Artist".into(),
        playing: true,
        artwork: None,
        actions: vec![MediaAction::Pause, MediaAction::VolumeUp],
    };
    handset
        .perform(&channel.set_media(Some(player.clone())))
        .await;
    loop {
        if let Update::Media(Some(current)) = desktop.next().await {
            assert_eq!(current, player);
            break;
        }
    }
    sender.send((6, MediaAction::Pause)).await.unwrap();
    sender.send((7, MediaAction::Next)).await.unwrap();
    for action in [MediaAction::Pause, MediaAction::VolumeUp] {
        sender.send((7, action)).await.unwrap();
        assert_eq!(
            handset.turn().await,
            vec![Step::MediaControl { session: 7, action }]
        );
    }
    handset.perform(&channel.set_media(None)).await;
    while !matches!(desktop.next().await, Update::Media(None)) {}
}

#[tokio::test]
async fn the_volume_follows_the_active_player_and_the_last_level_wins() {
    use tether_core::{MediaAction, MediaState, MediaVolume};
    let network = Network::start().await;
    let pairing = Pairing::create(&network.key()).await.unwrap();
    let mut desktop = start_with(
        pairing.clone(),
        Extras {
            volume: true,
            ..Extras::default()
        },
    );
    let channel = channel_for(&pairing);
    let mut handset = Handset::connect(channel.clone()).await;
    handset.answer_pull(None).await;
    let sender = loop {
        if let Update::VolumeControl(sender) = desktop.next().await {
            break sender;
        }
    };
    handset
        .perform(&channel.set_media(Some(MediaState {
            session: 7,
            app: "Player".into(),
            title: "Track".into(),
            artist: "Artist".into(),
            playing: true,
            artwork: None,
            actions: vec![MediaAction::VolumeUp],
        })))
        .await;
    let volume = MediaVolume {
        session: 7,
        level: 6,
        max: 15,
    };
    channel.set_media_volume(Some(volume));
    handset.turn().await;
    loop {
        if let Update::Volume(Some(current)) = desktop.next().await {
            assert_eq!(current, volume);
            break;
        }
    }
    for level in 7..=15 {
        sender.send(Some((7, level))).unwrap();
    }
    let mut level = 6;
    while level != 15 {
        let [
            Step::SetMediaVolume {
                session: 7,
                level: wanted,
            },
        ] = handset.turn().await[..]
        else {
            panic!("the phone was sent something else");
        };
        assert!(wanted > level);
        level = wanted;
    }
    sender.send(Some((7, 16))).unwrap();
    tokio::time::sleep(Duration::from_millis(200)).await;
    sender.send(Some((6, 3))).unwrap();
    tokio::time::sleep(Duration::from_millis(200)).await;
    sender.send(Some((7, 3))).unwrap();
    assert_eq!(
        handset.turn().await,
        vec![Step::SetMediaVolume {
            session: 7,
            level: 3
        }]
    );
    handset.perform(&channel.set_media_volume(None)).await;
    while !matches!(desktop.next().await, Update::Volume(None)) {}
}

#[tokio::test]
async fn the_bigger_player_gets_a_position_and_a_cover_and_can_jump() {
    use tether_core::{MediaProgress, MediaState};
    let network = Network::start().await;
    let pairing = Pairing::create(&network.key()).await.unwrap();
    let mut desktop = start_with(
        pairing.clone(),
        Extras {
            player: true,
            ..Extras::default()
        },
    );
    let channel = channel_for(&pairing);
    let mut handset = Handset::connect(channel.clone()).await;
    handset.answer_pull(None).await;
    let seeks = loop {
        if let Update::MediaSeek(sender) = desktop.next().await {
            break sender;
        }
    };
    let progress = MediaProgress {
        session: 7,
        position: 84_000,
        duration: Some(238_000),
        live: false,
        rate: 0,
        can_seek: true,
    };
    let cover = b"\xff\xd8cover".to_vec();
    let player = MediaState {
        session: 7,
        app: "Player".into(),
        title: "Track".into(),
        artist: "Artist".into(),
        playing: false,
        artwork: None,
        actions: Vec::new(),
    };
    handset.perform(&channel.set_media(Some(player))).await;
    channel.set_media_progress(Some(progress));
    channel.set_media_cover(7, Some(cover.clone()));
    handset.turn().await;
    while !matches!(desktop.next().await, Update::MediaProgress(Some(now)) if now == progress) {}
    while !matches!(desktop.next().await, Update::MediaCover(Some(now)) if now == cover) {}
    for (session, position) in [(6, 1), (7, 238_001), (7, 120_000)] {
        seeks.send((session, position)).await.unwrap();
    }
    assert_eq!(
        handset.turn().await,
        vec![Step::MediaSeek {
            session: 7,
            position: 120_000
        }]
    );
    handset.perform(&channel.set_media(None)).await;
    while !matches!(desktop.next().await, Update::Media(None)) {}
}

#[tokio::test]
async fn a_desktop_negotiates_and_toggles_dnd() {
    let network = Network::start().await;
    let pairing = Pairing::create(&network.key()).await.unwrap();
    let mut desktop = Running::start(pairing.clone());
    let channel = channel_for(&pairing);
    channel.set_dnd(DndState {
        available: true,
        on: false,
        can_turn_off: false,
    });
    let mut handset = Handset::connect(channel.clone()).await;
    let dnd = loop {
        if let Update::DndControl(dnd) = desktop.next().await {
            break dnd;
        }
    };
    loop {
        if let Update::Dnd(state) = desktop.next().await {
            assert!(state.available && !state.on && !state.can_turn_off);
            break;
        }
    }
    handset.answer_pull(None).await;

    dnd.send(true).await.unwrap();
    while handset.turn().await != vec![Step::SetDnd { on: true }] {}
    let steps = channel.set_dnd(DndState {
        available: true,
        on: true,
        can_turn_off: true,
    });
    handset.perform(&steps).await;
    loop {
        if let Update::Dnd(state) = desktop.next().await {
            assert!(state.available && state.on && state.can_turn_off);
            break;
        }
    }

    dnd.send(false).await.unwrap();
    while handset.turn().await != vec![Step::SetDnd { on: false }] {}
}

#[tokio::test]
async fn dnd_ignores_unnegotiated_state_and_refuses_manual_dnd_off() {
    let network = Network::start().await;
    let pairing = Pairing::create(&network.key()).await.unwrap();
    let mut desktop = Running::start(pairing.clone());
    let keys = KeyPair::generate().unwrap();
    let (mut phone, welcome) = RawPhone::connect(&pairing, &keys, vec![COLORS.into()]).await;
    assert!(
        matches!(welcome, Message::Welcome { features, .. } if features == vec![COLORS.to_string()])
    );

    let unsolicited = Message::dnd_state(DndState {
        available: true,
        on: true,
        can_turn_off: true,
    })
    .unwrap();
    phone
        .socket
        .send(Frame::binary(phone.session.send(&unsolicited).unwrap()))
        .await
        .unwrap();
    let colors = vec![0x0011_2233];
    phone
        .deliver(&Message::phone_colors(colors.clone()).unwrap())
        .await;
    loop {
        match desktop.next().await {
            Update::Dnd(_) | Update::DndControl(_) => panic!("accepted unnegotiated dnd"),
            Update::Colors(received) => {
                assert_eq!(received, colors);
                break;
            }
            _ => {}
        }
    }
    drop(phone);

    let (mut phone, welcome) = RawPhone::connect(&pairing, &keys, vec![DND.into()]).await;
    assert!(
        matches!(welcome, Message::Welcome { features, .. } if features == vec![DND.to_string()])
    );
    let dnd = loop {
        if let Update::DndControl(dnd) = desktop.next().await {
            break dnd;
        }
    };
    let manual = DndState {
        available: true,
        on: true,
        can_turn_off: false,
    };
    let sealed = phone
        .session
        .send(&Message::dnd_state(manual).unwrap())
        .unwrap();
    phone.socket.send(Frame::binary(sealed)).await.unwrap();
    loop {
        if let Update::Dnd(state) = desktop.next().await {
            assert_eq!(state, manual);
            break;
        }
    }
    dnd.send(false).await.unwrap();
    let colors = Message::phone_colors(vec![0x0044_5566]).unwrap();
    let sealed = phone.session.send(&colors).unwrap();
    phone.socket.send(Frame::binary(sealed)).await.unwrap();
    let reply = loop {
        if let Frame::Binary(frame) = timeout(WAIT, phone.socket.next())
            .await
            .unwrap()
            .unwrap()
            .unwrap()
        {
            break phone.session.receive(&frame).unwrap();
        }
    };
    assert!(matches!(reply, Message::Ack { of, .. } if of == *colors.id()));
}

#[tokio::test]
async fn a_desktop_negotiates_watches_and_controls_screen() {
    let network = Network::start().await;
    let pairing = Pairing::create(&network.key()).await.unwrap();
    let mut desktop = Running::start(pairing.clone());
    let channel = channel_for(&pairing);
    let allowed_idle = ScreenState {
        allowed: true,
        status: ScreenStatus::Idle,
        can_control: false,
        width: 0,
        height: 0,
    };
    channel.set_screen(allowed_idle);
    let mut handset = Handset::connect(channel.clone()).await;
    let screen = loop {
        if let Update::ScreenCommands(sender) = desktop.next().await {
            break sender;
        }
    };
    loop {
        if let Update::ScreenState(state) = desktop.next().await {
            assert_eq!(state, allowed_idle);
            break;
        }
    }
    handset.answer_pull(None).await;

    screen.send(ScreenCommand::Start).await.unwrap();
    while handset.turn().await != vec![Step::StartScreen] {}

    let live_read_only = ScreenState {
        allowed: true,
        status: ScreenStatus::Live,
        can_control: false,
        width: 486,
        height: 1080,
    };
    handset.perform(&channel.set_screen(live_read_only)).await;
    loop {
        if let Update::ScreenState(state) = desktop.next().await {
            assert_eq!(state, live_read_only);
            break;
        }
    }

    let mut jpeg = vec![0x33u8; MAX_SCREEN_CHUNK + 40];
    jpeg[0] = 0xff;
    jpeg[1] = 0xd8;
    handset
        .perform(&channel.send_screen_frame(5, 486, 1080, jpeg.clone()))
        .await;
    loop {
        if let Update::ScreenFrame(frame) = desktop.next().await {
            assert_eq!(frame.frame_id, 5);
            assert_eq!((frame.width, frame.height), (486, 1080));
            assert_eq!(frame.jpeg, jpeg);
            break;
        }
    }

    let live_control = ScreenState {
        can_control: true,
        ..live_read_only
    };
    handset.perform(&channel.set_screen(live_control)).await;
    loop {
        if let Update::ScreenState(state) = desktop.next().await {
            assert_eq!(state, live_control);
            break;
        }
    }

    let tap = ScreenControl::Tap { x: 0.4, y: 0.6 };
    screen
        .send(ScreenCommand::Control(tap.clone()))
        .await
        .unwrap();
    while handset.turn().await
        != vec![Step::ScreenControl {
            control: tap.clone(),
        }]
    {}

    screen.send(ScreenCommand::Stop).await.unwrap();
    while handset.turn().await != vec![Step::StopScreen] {}
}

fn live_with_control() -> ScreenState {
    ScreenState {
        allowed: true,
        status: ScreenStatus::Live,
        can_control: true,
        width: 486,
        height: 1080,
    }
}

#[tokio::test]
async fn typing_reaches_a_phone_that_offers_it() {
    let network = Network::start().await;
    let pairing = Pairing::create(&network.key()).await.unwrap();
    let mut desktop = Running::start(pairing.clone());
    let channel = channel_for(&pairing);
    channel.offer_typing(true);
    channel.set_screen(live_with_control());
    let mut handset = Handset::connect(channel).await;
    let mut screen = None;
    loop {
        match desktop.next().await {
            Update::ScreenCommands(sender) => screen = Some(sender),
            Update::ScreenTyping => break,
            _ => {}
        }
    }
    handset.answer_pull(None).await;
    while !matches!(desktop.next().await, Update::ScreenState(state) if state == live_with_control())
    {
    }

    let screen = screen.unwrap();
    for typed in [
        ScreenControl::Text {
            text: "Grüße 👋".into(),
        },
        ScreenControl::Key {
            key: ScreenKey::Backspace,
            count: 2,
        },
    ] {
        screen
            .send(ScreenCommand::Control(typed.clone()))
            .await
            .unwrap();
        while handset.turn().await
            != vec![Step::ScreenControl {
                control: typed.clone(),
            }]
        {}
    }
}

#[tokio::test]
async fn typing_is_never_sent_to_a_phone_that_does_not_offer_it() {
    let network = Network::start().await;
    let pairing = Pairing::create(&network.key()).await.unwrap();
    let mut desktop = Running::start(pairing.clone());
    let keys = KeyPair::generate().unwrap();
    let (mut phone, _) =
        RawPhone::connect(&pairing, &keys, vec![SCREEN.into(), SCREEN_CONTROL.into()]).await;
    phone
        .send(&Message::screen_state(live_with_control()).unwrap())
        .await;
    let mut screen = None;
    loop {
        match desktop.next().await {
            Update::ScreenCommands(sender) => screen = Some(sender),
            Update::ScreenTyping => panic!("the phone did not offer typing"),
            Update::ScreenState(state) if state.can_control => break,
            _ => {}
        }
    }
    let screen = screen.unwrap();
    for control in [
        ScreenControl::Text { text: "no".into() },
        ScreenControl::Key {
            key: ScreenKey::Enter,
            count: 1,
        },
        ScreenControl::Back,
    ] {
        screen.send(ScreenCommand::Control(control)).await.unwrap();
    }
    assert!(matches!(
        phone.receive().await,
        Message::ScreenControl {
            control: ScreenControl::Back,
            ..
        }
    ));
}

#[tokio::test]
async fn screen_ignores_unnegotiated_and_non_live_messages() {
    let network = Network::start().await;
    let pairing = Pairing::create(&network.key()).await.unwrap();
    let mut desktop = Running::start(pairing.clone());
    let keys = KeyPair::generate().unwrap();
    let (mut phone, welcome) = RawPhone::connect(&pairing, &keys, vec![COLORS.into()]).await;
    assert!(
        matches!(welcome, Message::Welcome { features, .. } if features == vec![COLORS.to_string()])
    );

    let state = Message::screen_state(ScreenState {
        allowed: true,
        status: ScreenStatus::Live,
        can_control: true,
        width: 320,
        height: 640,
    })
    .unwrap();
    let frame = Message::screen_frame(ScreenFrameChunk {
        frame_id: 1,
        chunk: 0,
        total: 1,
        width: 320,
        height: 640,
        data: b"\xff\xd8\xff\xe0".to_vec(),
    })
    .unwrap();
    for message in [state, frame] {
        let sealed = phone.session.send(&message).unwrap();
        phone.socket.send(Frame::binary(sealed)).await.unwrap();
    }
    let colors = vec![0x00aa_bbcc];
    phone
        .deliver(&Message::phone_colors(colors.clone()).unwrap())
        .await;
    loop {
        match desktop.next().await {
            Update::ScreenCommands(_) | Update::ScreenState(_) | Update::ScreenFrame(_) => {
                panic!("accepted unnegotiated screen message")
            }
            Update::Colors(received) => {
                assert_eq!(received, colors);
                break;
            }
            _ => {}
        }
    }
    drop(phone);

    let (mut phone, welcome) = RawPhone::connect(&pairing, &keys, vec![SCREEN.into()]).await;
    assert!(
        matches!(welcome, Message::Welcome { features, .. } if features == vec![SCREEN.to_string()])
    );
    let screen = loop {
        if let Update::ScreenCommands(sender) = desktop.next().await {
            break sender;
        }
    };
    let sealed = phone
        .session
        .send(
            &Message::screen_state(ScreenState {
                allowed: true,
                status: ScreenStatus::Live,
                can_control: true,
                width: 320,
                height: 640,
            })
            .unwrap(),
        )
        .unwrap();
    phone.socket.send(Frame::binary(sealed)).await.unwrap();
    loop {
        if let Update::ScreenState(state) = desktop.next().await {
            assert!(!state.can_control);
            break;
        }
    }
    screen
        .send(ScreenCommand::Control(ScreenControl::Back))
        .await
        .unwrap();
    let colors = Message::phone_colors(vec![0x0011_2233]).unwrap();
    let sealed = phone.session.send(&colors).unwrap();
    phone.socket.send(Frame::binary(sealed)).await.unwrap();
    let reply = loop {
        if let Frame::Binary(frame) = timeout(WAIT, phone.socket.next())
            .await
            .unwrap()
            .unwrap()
            .unwrap()
        {
            break phone.session.receive(&frame).unwrap();
        }
    };
    assert!(matches!(reply, Message::Ack { of, .. } if of == *colors.id()));
}

#[tokio::test]
async fn text_travels_both_ways_and_each_side_hears_it_arrived() {
    let network = Network::start().await;
    let pairing = Pairing::create(&network.key()).await.unwrap();
    let mut desktop = Running::start(pairing.clone());
    let channel = channel_for(&pairing);
    channel.set_text_receive(true);
    let mut handset = Handset::connect(channel.clone()).await;
    let texts = loop {
        if let Update::TextSender(texts) = desktop.next().await {
            break texts;
        }
    };
    loop {
        if let Update::TextReceive(receive) = desktop.next().await {
            assert!(receive);
            break;
        }
    }
    handset.answer_pull(None).await;

    texts.send((7, "https://example.com".into())).await.unwrap();
    let request = loop {
        if let [Step::ShowText { request, text }] = handset.turn().await.as_slice() {
            assert_eq!(text, "https://example.com");
            break request.clone();
        }
    };
    handset.perform(&channel.text_shown(request, true)).await;
    loop {
        if let Update::TextResult { token, accepted } = desktop.next().await {
            assert_eq!((token, accepted), (7, true));
            break;
        }
    }

    handset
        .perform(&channel.share_text(9, "from the phone".into()))
        .await;
    loop {
        if let Update::TextShared(text) = desktop.next().await {
            assert_eq!(text, "from the phone");
            break;
        }
    }
    while handset.turn().await != vec![Step::TextDelivered { token: 9 }] {}
}

#[tokio::test]
async fn text_is_not_sent_to_a_phone_that_has_not_allowed_it() {
    let network = Network::start().await;
    let pairing = Pairing::create(&network.key()).await.unwrap();
    let mut desktop = Running::start(pairing.clone());
    let keys = KeyPair::generate().unwrap();
    let (_phone, welcome) = RawPhone::connect(&pairing, &keys, vec![SHARE_TEXT.into()]).await;
    assert!(
        matches!(welcome, Message::Welcome { features, .. } if features == vec![SHARE_TEXT.to_string()])
    );
    let texts = loop {
        if let Update::TextSender(texts) = desktop.next().await {
            break texts;
        }
    };
    texts.send((3, "hello".into())).await.unwrap();
    loop {
        if let Update::TextResult { token, accepted } = desktop.next().await {
            assert_eq!((token, accepted), (3, false));
            break;
        }
    }
}

#[tokio::test]
async fn text_from_a_phone_that_did_not_negotiate_is_ignored() {
    let network = Network::start().await;
    let pairing = Pairing::create(&network.key()).await.unwrap();
    let mut desktop = Running::start(pairing.clone());
    let keys = KeyPair::generate().unwrap();
    let (mut phone, _) = RawPhone::connect(&pairing, &keys, vec![COLORS.into()]).await;
    phone
        .deliver(&Message::text_shared("sneaked".into()).unwrap())
        .await;
    phone
        .deliver(&Message::phone_colors(vec![0x0011_2233]).unwrap())
        .await;
    loop {
        match desktop.next().await {
            Update::TextShared(_) => panic!("unnegotiated text was reported"),
            Update::Colors(_) => break,
            _ => {}
        }
    }
}

fn ringing_call(call: u32) -> CallState {
    CallState {
        available: true,
        incoming: Some(IncomingCall {
            call,
            number: "555-0142".into(),
            name: "Alex".into(),
            can_decline: true,
            can_silence: true,
            silenced: false,
        }),
    }
}

#[tokio::test]
async fn a_desktop_declines_only_the_ringing_call() {
    let network = Network::start().await;
    let pairing = Pairing::create(&network.key()).await.unwrap();
    let mut desktop = Running::start(pairing.clone());
    let channel = channel_for(&pairing);
    channel.set_call(ringing_call(3));
    let mut handset = Handset::connect(channel.clone()).await;
    let control = loop {
        if let Update::CallControl(control) = desktop.next().await {
            break control;
        }
    };
    loop {
        if let Update::CallState(state) = desktop.next().await {
            assert_eq!(state, ringing_call(3));
            break;
        }
    }
    handset.answer_pull(None).await;

    control.send((2, CallAction::Decline)).await.unwrap();
    control.send((3, CallAction::Silence)).await.unwrap();
    let wanted = vec![Step::CallControl {
        call: 3,
        action: CallAction::Silence,
    }];
    loop {
        let steps = handset.turn().await;
        if !steps.is_empty() {
            assert_eq!(steps, wanted);
            break;
        }
    }
}

#[tokio::test]
async fn call_state_is_ignored_unless_negotiated() {
    let network = Network::start().await;
    let pairing = Pairing::create(&network.key()).await.unwrap();
    let mut desktop = Running::start(pairing.clone());
    let keys = KeyPair::generate().unwrap();
    let (mut phone, welcome) = RawPhone::connect(&pairing, &keys, vec![COLORS.into()]).await;
    assert!(
        matches!(welcome, Message::Welcome { features, .. } if !features.iter().any(|f| f == CALL_CONTROL))
    );
    let unsolicited = Message::call_state(ringing_call(1)).unwrap();
    phone
        .socket
        .send(Frame::binary(phone.session.send(&unsolicited).unwrap()))
        .await
        .unwrap();
    phone
        .deliver(&Message::phone_colors(vec![1]).unwrap())
        .await;
    loop {
        match desktop.next().await {
            Update::CallState(_) | Update::CallControl(_) => {
                panic!("accepted unnegotiated call control")
            }
            Update::Colors(_) => break,
            _ => {}
        }
    }
}

#[tokio::test]
async fn a_reply_reaches_the_phone_and_its_outcome_comes_back() {
    let network = Network::start().await;
    let pairing = Pairing::create(&network.key()).await.unwrap();
    let mut desktop = Running::start(pairing.clone());
    let channel = channel_for(&pairing);
    channel.allow_replies(true);
    let mut handset = Handset::connect(channel.clone()).await;
    handset.answer_pull(None).await;
    let sender = loop {
        if let Update::Replies(sender) = desktop.next().await {
            break sender;
        }
    };
    handset
        .perform(&channel.set_replyable("chat".into(), 5, true))
        .await;
    loop {
        if let Update::Replyable {
            key,
            time,
            replyable,
        } = desktop.next().await
        {
            assert_eq!((key.as_str(), time, replyable), ("chat", 5, true));
            break;
        }
    }
    let target = NotificationRef {
        key: "chat".into(),
        time: 5,
    };
    for (time, expected) in [(5, ReplyResult::Sent), (4, ReplyResult::Gone)] {
        let target = NotificationRef {
            time,
            ..target.clone()
        };
        sender
            .send(ReplyCommand {
                target: target.clone(),
                text: "see you".into(),
            })
            .await
            .unwrap();
        let steps = handset.turn().await;
        if let [Step::Reply { request, text, .. }] = steps.as_slice() {
            assert_eq!(text, "see you");
            let steps = channel.replied(request.clone(), ReplyResult::Sent);
            handset.perform(&steps).await;
        }
        loop {
            if let Update::Replied {
                target: answered,
                result,
            } = desktop.next().await
            {
                assert_eq!((answered, result), (target, Some(expected)));
                break;
            }
        }
    }
    sender
        .send(ReplyCommand {
            target: target.clone(),
            text: " ".into(),
        })
        .await
        .unwrap();
    loop {
        if let Update::Replied { result, .. } = desktop.next().await {
            assert_eq!(result, Some(ReplyResult::Failed));
            break;
        }
    }
}

#[tokio::test]
async fn recent_photos_reach_the_desktop_and_a_large_one_arrives_whole() {
    let network = Network::start().await;
    let pairing = Pairing::create(&network.key()).await.unwrap();
    let mut desktop = Running::start(pairing.clone());
    let channel = channel_for(&pairing);
    let mut handset = Handset::connect(channel.clone()).await;
    let commands = loop {
        if let Update::PhotoCommands(sender) = desktop.next().await {
            break sender;
        }
    };
    let steps = channel.set_photos(true);
    handset.perform(&steps).await;
    loop {
        if let Update::Photos(update) = desktop.next().await {
            assert_eq!(update, PhotoUpdate::Available(true));
            break;
        }
    }

    commands.send(PhotoCommand::List).await.unwrap();
    let request = loop {
        if let [Step::PullPhotos { request }] = handset.turn().await.as_slice() {
            break request.clone();
        }
    };
    let photo = Photo {
        id: 41,
        time: 1_700_000_000_000,
        thumbnail: vec![0xff, 0xd8, 1, 2, 3],
    };
    let steps = channel.recent_photos(request, Some(vec![photo.clone()]));
    handset.perform(&steps).await;
    loop {
        if let Update::Photos(update) = desktop.next().await {
            assert_eq!(update, PhotoUpdate::List(Some(vec![photo.clone()])));
            break;
        }
    }

    let picture: Vec<u8> = (0..PHOTO_CHUNK * 20 + 5).map(|i| (i % 251) as u8).collect();
    commands.send(PhotoCommand::Fetch(photo.id)).await.unwrap();
    let request = loop {
        if let [Step::ReadPhoto { request, photo: 41 }] = handset.turn().await.as_slice() {
            break request.clone();
        }
    };
    let steps = channel.photo_data(request, Some(picture.clone()));
    assert_eq!(steps.len(), usize::from(PHOTO_WINDOW));
    handset.perform(&steps).await;
    let serving = tokio::spawn(async move {
        loop {
            let steps = handset.turn().await;
            assert!(
                !steps
                    .iter()
                    .any(|step| matches!(step, Step::ReadPhoto { .. }))
            );
        }
    });
    loop {
        match desktop.next().await {
            Update::Photos(PhotoUpdate::Data { photo: 41, bytes }) => {
                assert_eq!(bytes, picture);
                break;
            }
            Update::Photos(update) => {
                assert!(matches!(update, PhotoUpdate::Progress { total: 21, .. }))
            }
            _ => {}
        }
    }
    serving.abort();
}

fn start_with_video(pairing: Pairing) -> Running {
    start_with_screen(pairing, true, true)
}

fn start_with_screen(pairing: Pairing, video: bool, sound: bool) -> Running {
    start_with(
        pairing,
        Extras {
            video,
            sound,
            ..Extras::default()
        },
    )
}

fn start_with(pairing: Pairing, extras: Extras) -> Running {
    let (sender, updates) = mpsc::channel(64);
    let (_, requests) = mpsc::channel(1);
    Running {
        updates,
        task: tokio::spawn(run_with_extras(
            pairing,
            sender,
            Timing::default(),
            requests,
            extras,
        )),
    }
}

fn start_with_clipboard(pairing: Pairing) -> Running {
    start_with(
        pairing,
        Extras {
            clipboard: true,
            ..Extras::default()
        },
    )
}

const LIVE: ScreenState = ScreenState {
    allowed: true,
    status: ScreenStatus::Live,
    can_control: false,
    width: 720,
    height: 1600,
};

fn video(size: usize) -> Vec<u8> {
    let mut data = vec![0x41u8; size];
    data[..5].copy_from_slice(&[0, 0, 0, 1, 0x65]);
    data
}

fn whole_video(frame_id: u32, key: bool) -> Message {
    Message::screen_video(ScreenVideoChunk {
        frame_id,
        chunk: 0,
        total: 1,
        width: 720,
        height: 1600,
        key,
        data: video(32),
    })
    .unwrap()
}

#[tokio::test]
async fn a_desktop_that_plays_video_receives_it_and_reports_each_picture() {
    let network = Network::start().await;
    let pairing = Pairing::create(&network.key()).await.unwrap();
    let mut desktop = start_with_video(pairing.clone());
    let channel = channel_for(&pairing);
    channel.set_screen(LIVE);
    let mut handset = Handset::connect(channel.clone()).await;
    let screen = loop {
        if let Update::ScreenCommands(sender) = desktop.next().await {
            break sender;
        }
    };
    handset.answer_pull(None).await;
    while !channel.desktop_plays_video() {
        handset.turn().await;
    }

    for (frame_id, key, size) in [(1, true, MAX_SCREEN_CHUNK * 2 + 9), (2, false, 700)] {
        let sent = video(size);
        handset
            .perform(&channel.send_screen_video(frame_id, 720, 1600, key, sent.clone()))
            .await;
        let shown = loop {
            if let Update::ScreenVideo(shown) = desktop.next().await {
                break shown;
            }
        };
        assert_eq!((shown.frame_id, shown.key), (frame_id, key));
        assert_eq!((shown.width, shown.height), (720, 1600));
        assert_eq!(shown.data, sent);
        while handset.turn().await != vec![Step::ScreenSeen { frame_id }] {}
    }

    screen.send(ScreenCommand::Refresh).await.unwrap();
    while handset.turn().await != vec![Step::RefreshScreen] {}
}

#[tokio::test]
async fn a_desktop_that_plays_sound_hears_it_only_while_the_screen_is_live() {
    let network = Network::start().await;
    let pairing = Pairing::create(&network.key()).await.unwrap();
    let mut desktop = start_with_video(pairing.clone());
    let keys = KeyPair::generate().unwrap();
    let offered = vec![SCREEN.into(), SCREEN_VIDEO.into(), SCREEN_SOUND.into()];
    let (mut phone, welcome) = RawPhone::connect(&pairing, &keys, offered.clone()).await;
    assert!(matches!(welcome, Message::Welcome { features, .. } if features == offered));

    let sound = |mark| Message::sound_packets(&[vec![mark; 300], vec![mark]]).unwrap();
    let idle = ScreenState {
        allowed: true,
        ..ScreenState::default()
    };
    phone.send(&Message::sound_state(true).unwrap()).await;
    phone.send(&sound(1)).await;
    phone.send(&Message::screen_state(LIVE).unwrap()).await;
    phone.send(&sound(2)).await;
    phone.send(&Message::screen_state(idle).unwrap()).await;
    phone.send(&sound(3)).await;
    phone.send(&Message::sound_state(false).unwrap()).await;

    let (mut heard, mut allowed) = (Vec::new(), Vec::new());
    while allowed.last() != Some(&false) {
        match desktop.next().await {
            Update::Sound(packets) => heard.push(packets),
            Update::SoundAllowed(now) => allowed.push(now),
            _ => {}
        }
    }
    assert_eq!(heard, [[vec![2; 300], vec![2]]]);
    assert_eq!(allowed, [true, false]);
}

#[tokio::test]
async fn a_desktop_hears_the_phone_without_its_screen_only_while_it_plays() {
    let network = Network::start().await;
    let pairing = Pairing::create(&network.key()).await.unwrap();
    let mut desktop = start_with_screen(pairing.clone(), false, true);
    let keys = KeyPair::generate().unwrap();
    let (mut phone, welcome) = RawPhone::connect(&pairing, &keys, vec![PHONE_SOUND.into()]).await;
    assert!(matches!(welcome, Message::Welcome { features, .. } if features == [PHONE_SOUND]));

    let sound = |mark| Message::sound_packets(&[vec![mark]]).unwrap();
    phone.send(&sound(1)).await;
    phone.send(&Message::sound_playing(true).unwrap()).await;
    phone.send(&Message::sound_playing(true).unwrap()).await;
    phone.send(&sound(2)).await;
    phone.send(&Message::sound_playing(false).unwrap()).await;
    phone.send(&sound(3)).await;
    phone.send(&Message::sound_playing(true).unwrap()).await;

    let (mut heard, mut playing) = (Vec::new(), Vec::new());
    while playing.len() < 3 {
        match desktop.next().await {
            Update::Sound(packets) => heard.push(packets),
            Update::SoundPlaying(now) => playing.push(now),
            _ => {}
        }
    }
    assert_eq!(heard, [[vec![2]]]);
    assert_eq!(playing, [true, false, true]);
}

#[tokio::test]
async fn sound_without_the_screen_is_ignored_unless_it_was_agreed() {
    let network = Network::start().await;
    for (sound, offered) in [(false, PHONE_SOUND), (true, SCREEN_SOUND)] {
        let pairing = Pairing::create(&network.key()).await.unwrap();
        let mut desktop = start_with_screen(pairing.clone(), false, sound);
        let keys = KeyPair::generate().unwrap();
        let offered = vec![offered.into(), COLORS.into()];
        let (mut phone, welcome) = RawPhone::connect(&pairing, &keys, offered).await;
        assert!(matches!(welcome, Message::Welcome { features, .. } if features == [COLORS]));
        phone.send(&Message::sound_playing(true).unwrap()).await;
        phone
            .send(&Message::sound_packets(&[vec![1]]).unwrap())
            .await;
        phone
            .deliver(&Message::phone_colors(vec![0x00aa_bbcc]).unwrap())
            .await;
        loop {
            match desktop.next().await {
                Update::Sound(_) | Update::SoundPlaying(_) => {
                    panic!("accepted sound that was not agreed")
                }
                Update::Colors(_) => break,
                _ => {}
            }
        }
    }
}

#[tokio::test]
async fn sound_is_left_out_and_ignored_without_video() {
    let network = Network::start().await;
    for (video, sound) in [(false, true), (true, false)] {
        let pairing = Pairing::create(&network.key()).await.unwrap();
        let mut desktop = start_with_screen(pairing.clone(), video, sound);
        let keys = KeyPair::generate().unwrap();
        let offered = [SCREEN, SCREEN_VIDEO, SCREEN_SOUND, COLORS];
        let offered = offered.map(String::from).to_vec();
        let (mut phone, welcome) = RawPhone::connect(&pairing, &keys, offered).await;
        assert!(
            matches!(welcome, Message::Welcome { features, .. } if !features.contains(&SCREEN_SOUND.to_string()))
        );
        phone.send(&Message::screen_state(LIVE).unwrap()).await;
        phone.send(&Message::sound_state(true).unwrap()).await;
        phone
            .send(&Message::sound_packets(&[vec![1]]).unwrap())
            .await;
        phone
            .deliver(&Message::phone_colors(vec![0x00aa_bbcc]).unwrap())
            .await;
        loop {
            match desktop.next().await {
                Update::Sound(_) | Update::SoundAllowed(_) => {
                    panic!("accepted sound that was not agreed")
                }
                Update::Colors(_) => break,
                _ => {}
            }
        }
    }
}

#[tokio::test]
async fn a_desktop_that_plays_video_measures_the_relay_too() {
    let network = Network::start().await;
    let pairing = Pairing::create(&network.key()).await.unwrap();
    let mut desktop = start_with_video(pairing);
    loop {
        if let Update::RelayLatency(elapsed) = desktop.next().await {
            assert!(elapsed < WAIT);
            break;
        }
    }
}

#[tokio::test]
async fn a_missing_picture_is_not_shown_and_asks_for_a_fresh_one() {
    let network = Network::start().await;
    let pairing = Pairing::create(&network.key()).await.unwrap();
    let mut desktop = start_with_video(pairing.clone());
    let keys = KeyPair::generate().unwrap();
    let offered = vec![SCREEN.into(), SCREEN_VIDEO.into()];
    let (mut phone, welcome) = RawPhone::connect(&pairing, &keys, offered.clone()).await;
    assert!(matches!(welcome, Message::Welcome { features, .. } if features == offered));

    phone.send(&whole_video(1, true)).await;
    phone.send(&Message::screen_state(LIVE).unwrap()).await;
    phone.send(&whole_video(2, true)).await;
    assert!(matches!(
        phone.receive().await,
        Message::ScreenSeen { frame_id: 2, .. }
    ));
    phone.send(&whole_video(4, false)).await;
    assert!(matches!(
        phone.receive().await,
        Message::ScreenSeen { frame_id: 4, .. }
    ));
    assert!(matches!(
        phone.receive().await,
        Message::ScreenRefresh { .. }
    ));
    phone.send(&whole_video(5, false)).await;
    phone.send(&whole_video(6, true)).await;

    let mut shown = Vec::new();
    while shown.last() != Some(&6) {
        if let Update::ScreenVideo(video) = desktop.next().await {
            shown.push(video.frame_id);
        }
    }
    assert_eq!(shown, [2, 6]);
}

#[tokio::test]
async fn a_desktop_without_video_leaves_it_out_and_ignores_it() {
    let network = Network::start().await;
    let pairing = Pairing::create(&network.key()).await.unwrap();
    let mut desktop = Running::start(pairing.clone());
    let keys = KeyPair::generate().unwrap();
    let offered = vec![SCREEN.into(), SCREEN_VIDEO.into(), COLORS.into()];
    let (mut phone, welcome) = RawPhone::connect(&pairing, &keys, offered).await;
    assert!(
        matches!(welcome, Message::Welcome { features, .. } if !features.contains(&SCREEN_VIDEO.to_string()))
    );
    phone.send(&Message::screen_state(LIVE).unwrap()).await;
    phone.send(&whole_video(1, true)).await;
    phone
        .deliver(&Message::phone_colors(vec![0x00aa_bbcc]).unwrap())
        .await;
    loop {
        match desktop.next().await {
            Update::ScreenVideo(_) => panic!("accepted video that was not agreed"),
            Update::Colors(_) => break,
            _ => {}
        }
    }
}

const BOTH_WAYS: ClipboardState = ClipboardState {
    send: true,
    receive: true,
};

impl Running {
    async fn clipboard_commands(&mut self) -> mpsc::Sender<ClipboardCommand> {
        loop {
            if let Update::ClipboardCommands(commands) = self.next().await {
                return commands;
            }
        }
    }

    async fn clipboard(&mut self) -> ClipboardUpdate {
        loop {
            if let Update::Clipboard(update) = self.next().await {
                return update;
            }
        }
    }
}

impl Handset {
    async fn connect_with_clipboard(channel: Arc<PhoneChannel>) -> Self {
        let mut handset = Self::connect(channel).await;
        handset.answer_pull(None).await;
        while handset.turn().await.is_empty() {}
        handset
    }

    async fn copied(&mut self) -> String {
        loop {
            if let [Step::SetClipboard { text }] = self.turn().await.as_slice() {
                return text.clone();
            }
        }
    }

    async fn share_clipboard_once_taken(&mut self, text: &str) {
        loop {
            let steps = self.channel.share_clipboard(text.into());
            if !steps.is_empty() {
                return self.perform(&steps).await;
            }
            self.turn().await;
        }
    }
}

#[tokio::test]
async fn what_is_copied_travels_both_ways() {
    let network = Network::start().await;
    let pairing = Pairing::create(&network.key()).await.unwrap();
    let mut desktop = start_with_clipboard(pairing.clone());
    let channel = channel_for(&pairing);
    channel.set_clipboard(BOTH_WAYS);
    let mut handset = Handset::connect_with_clipboard(channel).await;
    let commands = desktop.clipboard_commands().await;
    assert_eq!(desktop.clipboard().await, ClipboardUpdate::Phone(BOTH_WAYS));
    for command in [
        ClipboardCommand::Allow(BOTH_WAYS),
        ClipboardCommand::Copied("from the PC".into()),
    ] {
        commands.send(command).await.unwrap();
    }
    assert_eq!(handset.copied().await, "from the PC");
    handset.share_clipboard_once_taken("from the phone").await;
    assert_eq!(
        desktop.clipboard().await,
        ClipboardUpdate::Copied("from the phone".into())
    );
}

#[tokio::test]
async fn nothing_copied_leaves_a_pc_until_both_sides_allow_it() {
    let network = Network::start().await;
    let pairing = Pairing::create(&network.key()).await.unwrap();
    let mut desktop = start_with_clipboard(pairing.clone());
    let keys = KeyPair::generate().unwrap();
    let (mut phone, _) = RawPhone::connect(&pairing, &keys, vec![CLIPBOARD.into()]).await;
    let commands = desktop.clipboard_commands().await;
    for command in [
        ClipboardCommand::Copied("the PC has it off".into()),
        ClipboardCommand::Allow(BOTH_WAYS),
        ClipboardCommand::Copied("the phone has it off".into()),
        ClipboardCommand::Allow(ClipboardState::default()),
        ClipboardCommand::Allow(BOTH_WAYS),
    ] {
        commands.send(command).await.unwrap();
    }
    for on in [true, false, true] {
        let Message::ClipboardState { send, receive, .. } = phone.receive().await else {
            panic!("copied text left the PC");
        };
        assert_eq!((send, receive), (on, on));
    }
    phone
        .send(&Message::clipboard_state(BOTH_WAYS).unwrap())
        .await;
    assert_eq!(desktop.clipboard().await, ClipboardUpdate::Phone(BOTH_WAYS));
    for text in ["both have it on", "x".repeat(50_000).as_str(), "the last"] {
        commands
            .send(ClipboardCommand::Copied(text.into()))
            .await
            .unwrap();
    }
    for text in ["both have it on", "the last"] {
        let Message::ClipboardText { data, .. } = phone.receive().await else {
            panic!("expected what the PC copied");
        };
        assert_eq!(Message::clipboard_text_of(&data).as_deref(), Some(text));
    }
}

#[tokio::test]
async fn a_pc_that_takes_nothing_drops_what_the_phone_copied() {
    let network = Network::start().await;
    let pairing = Pairing::create(&network.key()).await.unwrap();
    let mut desktop = start_with_clipboard(pairing.clone());
    let keys = KeyPair::generate().unwrap();
    let (mut phone, welcome) = RawPhone::connect(&pairing, &keys, vec![CLIPBOARD.into()]).await;
    assert!(matches!(welcome, Message::Welcome { features, .. } if features == [CLIPBOARD]));
    let commands = desktop.clipboard_commands().await;
    phone
        .send(&Message::clipboard_text("too early").unwrap())
        .await;
    phone
        .send(&Message::clipboard_state(BOTH_WAYS).unwrap())
        .await;
    assert_eq!(desktop.clipboard().await, ClipboardUpdate::Phone(BOTH_WAYS));
    commands
        .send(ClipboardCommand::Allow(BOTH_WAYS))
        .await
        .unwrap();
    assert!(matches!(
        phone.receive().await,
        Message::ClipboardState {
            send: true,
            receive: true,
            ..
        }
    ));
    phone
        .send(&Message::clipboard_text("in time").unwrap())
        .await;
    assert_eq!(
        desktop.clipboard().await,
        ClipboardUpdate::Copied("in time".into())
    );
}

#[tokio::test]
async fn clipboard_messages_without_agreement_are_ignored() {
    let network = Network::start().await;
    for (asks, offered) in [(false, CLIPBOARD), (true, "something else")] {
        let pairing = Pairing::create(&network.key()).await.unwrap();
        let mut desktop = if asks {
            start_with_clipboard(pairing.clone())
        } else {
            Running::start(pairing.clone())
        };
        let keys = KeyPair::generate().unwrap();
        let offers = vec![COLORS.into(), offered.into()];
        let (mut phone, welcome) = RawPhone::connect(&pairing, &keys, offers).await;
        assert!(matches!(welcome, Message::Welcome { features, .. } if features == [COLORS]));
        phone
            .send(&Message::clipboard_state(BOTH_WAYS).unwrap())
            .await;
        phone
            .send(&Message::clipboard_text("sneaked").unwrap())
            .await;
        phone
            .deliver(&Message::phone_colors(vec![0x0011_2233]).unwrap())
            .await;
        loop {
            match desktop.next().await {
                Update::Clipboard(_) | Update::ClipboardCommands(_) => {
                    panic!("the clipboard was used without agreement")
                }
                Update::Colors(_) => break,
                _ => {}
            }
        }
    }
}
