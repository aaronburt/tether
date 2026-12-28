use tether_core::{
    ChannelId, KeyPair, LinkState, Message, Notification, PairingCode, PhoneChannel, Responder,
    Secret, Step, generate_phone_keys,
};

const PRESENT: &str = r#"{"type":"joined","peer_present":true}"#;

fn setup() -> (KeyPair, PairingCode, std::sync::Arc<PhoneChannel>) {
    let desktop = KeyPair::generate().unwrap();
    let code = PairingCode {
        relay: "ws://relay.invalid/".into(),
        channel: ChannelId::generate().unwrap(),
        token: Secret::generate().unwrap(),
        desktop_key: *desktop.public(),
        psk: Secret::generate().unwrap(),
    };
    let keys = generate_phone_keys().unwrap();
    let channel = PhoneChannel::new(code.encode(), keys.private_key, keys.public_key).unwrap();
    (desktop, code, channel)
}

fn sent(steps: &[Step]) -> &[u8] {
    match steps.first() {
        Some(Step::Send { frame }) => frame,
        other => panic!("nothing sent: {other:?}"),
    }
}

fn note() -> Notification {
    Notification {
        key: "k".into(),
        app: "a".into(),
        title: "t".into(),
        text: "secret words".into(),
        time: 1,
    }
}

#[test]
fn unacknowledged_messages_are_capped_and_a_forged_reply_is_refused() {
    let (desktop, code, channel) = setup();
    let greeting = channel.received_text(PRESENT.into());
    let (pending, reply) =
        Responder::accept(&desktop, &code.psk, &code.channel, None, sent(&greeting)).unwrap();
    let secured = channel.received_frame(reply);
    assert_eq!(
        secured.last(),
        Some(&Step::Changed {
            state: LinkState::Secured
        })
    );
    let (mut session, _, _) = pending.confirm(sent(&secured)).unwrap();

    for _ in 0..150 {
        let steps = channel.notify(note());
        let message = session.receive(sent(&steps)).unwrap();
        assert!(matches!(message, Message::NotificationPosted { .. }));
    }
    assert_eq!(channel.unacknowledged(), 100);
    assert_eq!(channel.received_frame(vec![0; 64]), vec![Step::Reconnect]);
    assert!(channel.notify(note()).is_empty());

    channel.received_text(PRESENT.into());
    assert_eq!(channel.received_frame(vec![1; 96]), vec![Step::Reconnect]);
}

#[test]
fn a_revoked_channel_is_reported_as_refused() {
    let (_, _, channel) = setup();
    assert_eq!(
        channel.received_text(r#"{"type":"error","reason":"refused"}"#.into()),
        vec![Step::Changed {
            state: LinkState::Refused
        }]
    );
    assert_eq!(
        channel.received_text("nonsense".into()),
        vec![Step::Reconnect]
    );
}

#[test]
fn being_replaced_leads_to_a_prompt_reconnect() {
    let (_, _, channel) = setup();
    assert_eq!(
        channel.received_text(r#"{"type":"error","reason":"replaced"}"#.into()),
        vec![Step::Reconnect]
    );
}

const ICON: &[u8] = b"\x89PNG\r\n\x1a\nicon";

fn secured(desktop: &KeyPair, code: &PairingCode, channel: &PhoneChannel) -> tether_core::Session {
    let greeting = channel.received_text(PRESENT.into());
    let (pending, reply) =
        Responder::accept(desktop, &code.psk, &code.channel, None, sent(&greeting)).unwrap();
    let steps = channel.received_frame(reply);
    let (mut session, _, hello) = pending.confirm(sent(&steps)).unwrap();
    received(&mut session, &steps[1..]);
    assert!(
        matches!(hello, Message::Hello { features, .. } if features.contains(&"icons".to_string()))
    );
    session
}

fn received(session: &mut tether_core::Session, steps: &[Step]) -> Vec<Message> {
    steps
        .iter()
        .filter_map(|step| match step {
            Step::Send { frame } => Some(session.receive(frame).unwrap()),
            _ => None,
        })
        .collect()
}

#[test]
fn a_desktop_that_never_asks_for_icons_is_sent_none() {
    let (desktop, code, channel) = setup();
    let mut session = secured(&desktop, &code, &channel);
    channel.set_icon("a".into(), ICON.to_vec());
    let messages = received(&mut session, &channel.notify(note()));
    assert!(matches!(
        messages.as_slice(),
        [Message::NotificationPosted { .. }]
    ));
}

#[test]
fn each_icon_is_sent_once_a_session_to_a_desktop_that_asks() {
    let (desktop, code, channel) = setup();
    channel.set_icon("a".into(), ICON.to_vec());
    for _ in 0..2 {
        let mut session = secured(&desktop, &code, &channel);
        let welcome = Message::welcome(vec!["icons".into()]).unwrap();
        let answer = channel.received_frame(session.send(&welcome).unwrap());
        let mut messages = received(&mut session, &answer);
        messages.extend(received(&mut session, &channel.notify(note())));
        messages.extend(received(&mut session, &channel.notify(note())));
        let icons = messages
            .iter()
            .filter(|m| matches!(m, Message::AppIcon { app, .. } if app == "a"))
            .count();
        assert_eq!(icons, 1);
        assert!(matches!(
            messages.last(),
            Some(Message::NotificationPosted { .. })
        ));
    }
}
