mod support;

use support::*;
use tether_core::{
    ChannelId, Error, Initiator, KeyPair, Message, Notification, Refusal, RelayEvent, Responder,
    Role, Secret, Session,
};
use tether_relay::Limits;

struct Desktop {
    keys: KeyPair,
    psk: Secret,
    channel: ChannelId,
    token: Secret,
}

impl Desktop {
    async fn register(url: &str, key: &Secret) -> Self {
        let (channel, token) = register(url, key).await;
        Self {
            keys: KeyPair::generate().unwrap(),
            psk: Secret::generate().unwrap(),
            channel,
            token,
        }
    }
}

struct Link {
    phone: Client,
    phone_session: Session,
    desktop: Client,
    desktop_session: Session,
}

impl Link {
    async fn open(url: &str, phone_keys: &KeyPair, pc: &Desktop) -> Self {
        let (mut desktop, _) = join(url, Role::Desktop, pc.channel, &pc.token).await;
        let (mut phone, present) = join(url, Role::Phone, pc.channel, &pc.token).await;
        assert!(present);
        desktop.expect(RelayEvent::Peer { present: true }).await;

        let (initiator, first) =
            Initiator::start(phone_keys, pc.keys.public(), &pc.psk, &pc.channel).unwrap();
        phone.send(first).await;
        let (pending, reply) =
            Responder::accept(&pc.keys, &pc.psk, &pc.channel, None, &desktop.frame().await)
                .unwrap();
        desktop.send(reply).await;
        let mut phone_session = initiator.finish(&phone.frame().await).unwrap();
        let hello = Message::hello(vec!["notifications".into()]).unwrap();
        phone.send(phone_session.send(&hello).unwrap()).await;
        let (desktop_session, _, _) = pending.confirm(&desktop.frame().await).unwrap();
        Self {
            phone,
            phone_session,
            desktop,
            desktop_session,
        }
    }

    async fn deliver(&mut self, text: &str) {
        let sent = note(text);
        let frame = self.phone_session.send(&sent).unwrap();
        self.phone.send(frame).await;
        let frame = self.desktop.frame().await;
        assert_eq!(self.desktop_session.receive(&frame).unwrap(), sent);

        let ack = Message::ack(sent.id().clone()).unwrap();
        let frame = self.desktop_session.send(&ack).unwrap();
        self.desktop.send(frame).await;
        let frame = self.phone.frame().await;
        assert_eq!(self.phone_session.receive(&frame).unwrap(), ack);
    }
}

fn note(text: &str) -> Message {
    Message::notification_posted(Notification {
        key: "0|com.example|1".into(),
        app: "Example".into(),
        title: "Title".into(),
        text: text.into(),
        time: 1,
    })
    .unwrap()
}

fn contains(haystack: &[u8], needle: &[u8]) -> bool {
    haystack
        .windows(needle.len())
        .any(|window| window == needle)
}

#[tokio::test]
async fn two_pcs_a_phone_and_a_listener_each_see_only_what_they_should() {
    const FOR_A: &str = "test-phrase-for-desktop-a";
    const FOR_B: &str = "test-phrase-for-desktop-b";
    let data = Scratch::new();
    let key = Secret::generate().unwrap();
    let relay = start(data.path(), &key, Limits::default()).await;
    let (wire, recording) = recording_proxy(relay.clone()).await;

    let a = Desktop::register(&wire, &key).await;
    let b = Desktop::register(&wire, &key).await;
    let (phone_a, phone_b) = (KeyPair::generate().unwrap(), KeyPair::generate().unwrap());
    let mut link_a = Link::open(&wire, &phone_a, &a).await;
    let mut link_b = Link::open(&wire, &phone_b, &b).await;

    for _ in 0..3 {
        link_a.deliver(FOR_A).await;
        link_b.deliver(FOR_B).await;
    }

    let frame_a = link_a.phone_session.send(&note(FOR_A)).unwrap();
    assert_eq!(
        link_b.desktop_session.receive(&frame_a),
        Err(Error::Decrypt)
    );
    let frame_b = link_b.phone_session.send(&note(FOR_B)).unwrap();
    assert_eq!(
        link_a.desktop_session.receive(&frame_b),
        Err(Error::Decrypt)
    );

    let recorded = recording.lock().unwrap().clone();
    assert!(recorded.len() >= 30, "only {} recorded", recorded.len());
    for message in &recorded {
        for phrase in [FOR_A, FOR_B, "Example", "notification.posted", "features"] {
            assert!(
                !contains(message, phrase.as_bytes()),
                "{phrase} in the clear"
            );
        }
    }
    let listener = KeyPair::generate().unwrap();
    for message in &recorded {
        for pc in [&a, &b] {
            let guess = Secret::generate().unwrap();
            assert!(Responder::accept(&listener, &guess, &pc.channel, None, message).is_err());
        }
    }
}

#[tokio::test]
async fn a_listener_without_the_token_gets_nothing_and_with_it_reads_nothing() {
    let data = Scratch::new();
    let key = Secret::generate().unwrap();
    let relay = start(data.path(), &key, Limits::default()).await;
    let pc = Desktop::register(&relay, &key).await;

    let mut outsider = Client::open(&relay).await;
    outsider
        .request(&join_request(
            Role::Desktop,
            pc.channel,
            &Secret::generate().unwrap(),
        ))
        .await;
    outsider.refused(Refusal::Refused).await;

    let (mut listener, _) = join(&relay, Role::Desktop, pc.channel, &pc.token).await;
    let (mut phone, _) = join(&relay, Role::Phone, pc.channel, &pc.token).await;
    listener.expect(RelayEvent::Peer { present: true }).await;
    let keys = KeyPair::generate().unwrap();
    let (_, first) = Initiator::start(&keys, pc.keys.public(), &pc.psk, &pc.channel).unwrap();
    phone.send(first).await;
    let overheard = listener.frame().await;
    let listeners_own = KeyPair::generate().unwrap();
    assert_eq!(
        Responder::accept(&listeners_own, &pc.psk, &pc.channel, None, &overheard).err(),
        Some(Error::Handshake)
    );
}
