use tether_core::{
    CALL_CONTROL, CALLS, CLIPBOARD, COLORS, CallAction, CallEntry, CallKind, CallState, ChannelId,
    ClipboardState, DND, DndState, FindState, IncomingCall, KeyPair, LOCATION, LinkState,
    LocationFix, MAX_CALLS, MAX_CLIPBOARD_TEXT, MAX_PHOTO_BYTES, MAX_SCREEN_CHUNK,
    MAX_SCREEN_FRAME_BYTES, Message, Notification, PHONE_SOUND, PHONE_STATUS, PHOTO_CHUNK, PHOTOS,
    PairingCode, PhoneChannel, PhoneNetwork, PhoneStatus, PowerState, REPLY, RING, ReplyResult,
    Responder, SCREEN, SCREEN_CONTROL, SCREEN_SOUND, SCREEN_TYPING, SCREEN_VIDEO, SHARE_TEXT,
    ScreenControl, ScreenKey, ScreenState, ScreenStatus, Secret, Session, Step,
    generate_phone_keys,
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
    received(&mut session, &secured[1..]);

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

#[test]
fn dismissal_requires_negotiation_on_each_connection() {
    let (desktop, code, channel) = setup();
    let mut session = secured(&desktop, &code, &channel);
    let welcome = Message::welcome(vec![tether_core::DISMISS.into()]).unwrap();
    assert!(
        channel
            .received_frame(session.send(&welcome).unwrap())
            .is_empty()
    );
    let item = tether_core::NotificationRef {
        key: "k".into(),
        time: 42,
    };
    let dismiss = Message::dismiss(vec![item.clone()]).unwrap();
    assert_eq!(
        channel.received_frame(session.send(&dismiss).unwrap()),
        vec![Step::Dismiss { items: vec![item] }]
    );
    let mut next = secured(&desktop, &code, &channel);
    assert_eq!(
        channel.received_frame(next.send(&dismiss).unwrap()),
        vec![Step::Reconnect]
    );
}

#[test]
fn notification_pull_requires_negotiation_in_the_current_session() {
    let (desktop, code, channel) = setup();
    let mut session = secured(&desktop, &code, &channel);
    let pull = Message::notifications_pull().unwrap();
    assert_eq!(
        channel.received_frame(session.send(&pull).unwrap()),
        vec![Step::Reconnect],
    );

    let mut session = secured(&desktop, &code, &channel);
    let welcome = Message::welcome(vec![tether_core::NOTIFICATION_PULL.into()]).unwrap();
    assert!(
        channel
            .received_frame(session.send(&welcome).unwrap())
            .is_empty()
    );
    let request = pull.id().as_str().to_owned();
    assert_eq!(
        channel.received_frame(session.send(&pull).unwrap()),
        vec![Step::PullNotifications {
            request: request.clone()
        }],
    );
    assert!(
        channel
            .active_notifications("old request".into(), Some(vec![note()]))
            .is_empty()
    );

    let notifications = vec![note(); tether_core::MAX_NOTIFICATIONS + 1];
    let steps = channel.active_notifications(request.clone(), Some(notifications));
    let messages = received(&mut session, &steps);
    assert_eq!(messages.len(), tether_core::MAX_NOTIFICATIONS + 1);
    assert!(
        messages[..tether_core::MAX_NOTIFICATIONS]
            .iter()
            .all(|message| {
                matches!(message, Message::NotificationsItem { of, notification, .. }
            if of == pull.id() && notification == &note())
            })
    );
    assert!(
        matches!(messages.last(), Some(Message::NotificationsComplete { of, available: true, .. }) if of == pull.id())
    );
    assert!(channel.active_notifications(request, None).is_empty());
    assert_eq!(channel.unacknowledged(), 0);

    let mut session = secured(&desktop, &code, &channel);
    assert_eq!(
        channel.received_frame(session.send(&pull).unwrap()),
        vec![Step::Reconnect],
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
    assert!(matches!(
        hello,
        Message::Hello { features, .. }
            if features.contains(&"icons".to_string()) && features.contains(&CALLS.to_string())
            && features.contains(&PHONE_STATUS.to_string())
    ));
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

fn call(key: &str) -> CallEntry {
    CallEntry {
        key: key.into(),
        number: "555-0199".into(),
        name: "Example Caller".into(),
        kind: CallKind::Missed,
        time: 1_700_000_000_000,
        duration: 0,
    }
}

fn call_keys(messages: &[Message]) -> Vec<String> {
    messages
        .iter()
        .filter_map(|message| match message {
            Message::CallLogged { key, .. } => Some(key.clone()),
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

#[test]
fn a_desktop_that_omits_calls_is_sent_none() {
    let (desktop, code, channel) = setup();
    assert!(channel.set_calls(vec![call("1")]).is_empty());
    let mut session = secured(&desktop, &code, &channel);
    let welcome = Message::welcome(vec!["icons".into()]).unwrap();
    let answer = channel.received_frame(session.send(&welcome).unwrap());
    assert!(received(&mut session, &answer).is_empty());
    assert!(channel.set_calls(vec![call("2"), call("1")]).is_empty());
}

#[test]
fn calls_are_capped_deduped_resent_on_reconnect_and_cleared() {
    let (desktop, code, channel) = setup();
    let mut initial: Vec<CallEntry> = (0..60).map(|i| call(&i.to_string())).collect();
    initial[0] = call(&"k".repeat(513));
    assert!(channel.set_calls(initial).is_empty());
    let expected: Vec<String> = (1..MAX_CALLS).map(|i| i.to_string()).collect();

    for round in 0..2 {
        let mut session = secured(&desktop, &code, &channel);
        let welcome = Message::welcome(vec![CALLS.into()]).unwrap();
        let answer = channel.received_frame(session.send(&welcome).unwrap());
        let sent_keys = call_keys(&received(&mut session, &answer));
        if round == 0 {
            assert_eq!(sent_keys, expected);
            assert!(
                channel
                    .set_calls((1..MAX_CALLS).map(|i| call(&i.to_string())).collect())
                    .is_empty()
            );
            let mut with_new: Vec<CallEntry> = vec![call("new")];
            with_new.extend((1..MAX_CALLS).map(|i| call(&i.to_string())));
            let live = received(&mut session, &channel.set_calls(with_new));
            assert_eq!(call_keys(&live), vec!["new".to_string()]);
            let batch_r: Vec<CallEntry> = (0..MAX_CALLS).map(|i| call(&format!("r{i}"))).collect();
            assert_eq!(
                call_keys(&received(&mut session, &channel.set_calls(batch_r))).len(),
                MAX_CALLS
            );
        } else {
            let expected_after: Vec<String> = (0..MAX_CALLS).map(|i| format!("r{i}")).collect();
            assert_eq!(sent_keys, expected_after);
        }
    }

    assert!(channel.set_calls(Vec::new()).is_empty());
    let mut session = secured(&desktop, &code, &channel);
    let welcome = Message::welcome(vec![CALLS.into()]).unwrap();
    let answer = channel.received_frame(session.send(&welcome).unwrap());
    assert!(received(&mut session, &answer).is_empty());
}

#[test]
fn calls_do_not_enter_or_evict_the_unacknowledged_queue() {
    let (desktop, code, channel) = setup();
    let mut session = secured(&desktop, &code, &channel);
    let welcome = Message::welcome(vec![CALLS.into()]).unwrap();
    channel.received_frame(session.send(&welcome).unwrap());

    let batch: Vec<CallEntry> = (0..60).map(|i| call(&i.to_string())).collect();
    let sent_calls = received(&mut session, &channel.set_calls(batch));
    assert_eq!(call_keys(&sent_calls).len(), MAX_CALLS);
    assert_eq!(channel.unacknowledged(), 0);

    for i in 0..80 {
        let mut n = note();
        n.key = format!("n{i}");
        received(&mut session, &channel.notify(n));
    }
    assert_eq!(channel.unacknowledged(), 80);

    let extra: Vec<CallEntry> = (60..110).map(|i| call(&i.to_string())).collect();
    let sent_extra = received(&mut session, &channel.set_calls(extra));
    assert_eq!(call_keys(&sent_extra).len(), MAX_CALLS);
    assert_eq!(channel.unacknowledged(), 80);

    let greeting = channel.received_text(PRESENT.into());
    let (pending, reply) =
        Responder::accept(&desktop, &code.psk, &code.channel, None, sent(&greeting)).unwrap();
    let steps = channel.received_frame(reply);
    let (mut next, _, _) = pending.confirm(sent(&steps)).unwrap();
    let replayed_notes = received(&mut next, &steps[1..])
        .into_iter()
        .filter(|m| matches!(m, Message::NotificationPosted { .. }))
        .count();
    assert_eq!(replayed_notes, 80);
    let welcome = Message::welcome(vec![CALLS.into()]).unwrap();
    let answer = channel.received_frame(next.send(&welcome).unwrap());
    assert_eq!(call_keys(&received(&mut next, &answer)).len(), MAX_CALLS);
}

fn colors_of(messages: &[Message]) -> Vec<Vec<u32>> {
    messages
        .iter()
        .filter_map(|message| match message {
            Message::PhoneColors { colors, .. } => Some(colors.clone()),
            _ => None,
        })
        .collect()
}

#[test]
fn a_desktop_that_omits_colors_is_sent_none() {
    let (desktop, code, channel) = setup();
    assert!(channel.set_colors(vec![1]).is_empty());
    let mut session = secured(&desktop, &code, &channel);
    let welcome = session
        .send(&Message::welcome(vec![CALLS.into()]).unwrap())
        .unwrap();
    assert!(colors_of(&received(&mut session, &channel.received_frame(welcome))).is_empty());
    assert!(channel.set_colors(vec![2]).is_empty());
}

#[test]
fn colors_are_sent_on_change_and_again_after_reconnecting() {
    let (desktop, code, channel) = setup();
    assert!(channel.set_colors(vec![1, 2, 3, 4]).is_empty());
    let mut session = secured(&desktop, &code, &channel);
    let welcome = session
        .send(&Message::welcome(vec![COLORS.into()]).unwrap())
        .unwrap();
    let answer = channel.received_frame(welcome);
    assert_eq!(
        colors_of(&received(&mut session, &answer)),
        vec![vec![1, 2, 3]]
    );
    assert!(channel.set_colors(vec![1, 2, 3]).is_empty());
    let changed = received(&mut session, &channel.set_colors(Vec::new()));
    assert_eq!(colors_of(&changed), vec![Vec::<u32>::new()]);
    assert_eq!(channel.unacknowledged(), 0);

    let mut next = secured(&desktop, &code, &channel);
    let welcome = next
        .send(&Message::welcome(vec![COLORS.into()]).unwrap())
        .unwrap();
    let answer = channel.received_frame(welcome);
    assert_eq!(
        colors_of(&received(&mut next, &answer)),
        vec![Vec::<u32>::new()]
    );
}

#[test]
fn phone_status_sends_only_the_latest_reading_after_each_negotiation() {
    let (desktop, code, channel) = setup();
    let mut reading = PhoneStatus {
        name: "Example phone".into(),
        battery: Some(64),
        power: PowerState::Charging,
        network: PhoneNetwork::Wifi,
    };
    assert!(channel.set_phone_status(reading.clone()).is_empty());
    let mut first = secured(&desktop, &code, &channel);
    reading.battery = Some(65);
    assert!(channel.set_phone_status(reading.clone()).is_empty());
    let request = Message::welcome(vec![PHONE_STATUS.into()]).unwrap();
    let steps = channel.received_frame(first.send(&request).unwrap());
    assert!(matches!(received(&mut first, &steps).as_slice(),
        [Message::PhoneStatus { status, .. }] if status == &reading));
    assert!(channel.set_phone_status(reading.clone()).is_empty());
    reading.network = PhoneNetwork::Mobile;
    let steps = channel.set_phone_status(reading.clone());
    assert!(matches!(received(&mut first, &steps).as_slice(),
        [Message::PhoneStatus { status, .. }] if status == &reading));
    assert_eq!(channel.unacknowledged(), 0);

    let mut older = secured(&desktop, &code, &channel);
    reading.power = PowerState::OnBattery;
    assert!(channel.set_phone_status(reading.clone()).is_empty());
    let skip = Message::welcome(vec![COLORS.into()]).unwrap();
    let steps = channel.received_frame(older.send(&skip).unwrap());
    assert!(received(&mut older, &steps).is_empty());
    reading.battery = None;
    assert!(channel.set_phone_status(reading.clone()).is_empty());
    let mut next = secured(&desktop, &code, &channel);
    let steps = channel.received_frame(next.send(&request).unwrap());
    assert!(matches!(received(&mut next, &steps).as_slice(),
        [Message::PhoneStatus { status, .. }] if status == &reading));
    reading.battery = Some(101);
    assert!(channel.set_phone_status(reading.clone()).is_empty());
    reading.battery = None;
    assert!(channel.set_phone_status(reading).is_empty());
}

#[test]
fn local_phone_names_are_cleaned_and_truncated_on_character_boundaries() {
    let (desktop, code, channel) = setup();
    let mut session = secured(&desktop, &code, &channel);
    let request = Message::welcome(vec![PHONE_STATUS.into()]).unwrap();
    channel.received_frame(session.send(&request).unwrap());
    for (name, expected) in [
        (" \r\n ".into(), "Android phone".into()),
        (" Phone\n1 ".into(), "Phone1".into()),
        ("☎".repeat(50), "☎".repeat(42)),
    ] {
        let steps = channel.set_phone_status(PhoneStatus {
            name,
            battery: None,
            power: PowerState::Unknown,
            network: PhoneNetwork::Unknown,
        });
        assert!(matches!(received(&mut session, &steps).as_slice(),
            [Message::PhoneStatus { status, .. }] if status.name == expected));
    }
}

#[test]
fn volume_requires_negotiation_the_current_player_and_a_level_in_range() {
    use tether_core::{MEDIA, MEDIA_VOLUME, MediaAction, MediaState, MediaVolume};

    let (desktop, code, channel) = setup();
    let playing = |session| MediaState {
        session,
        title: "Track".into(),
        artist: String::new(),
        app: "Player".into(),
        playing: true,
        actions: vec![MediaAction::VolumeUp],
        artwork: None,
    };
    let volume = |session, level| {
        Some(MediaVolume {
            session,
            level,
            max: 15,
        })
    };
    channel.set_media(Some(playing(5)));
    channel.set_media_volume(volume(5, 6));
    for (features, agreed) in [
        (vec![MEDIA, MEDIA_VOLUME], true),
        (vec![MEDIA], false),
        (vec![MEDIA_VOLUME], false),
        (vec![MEDIA, MEDIA_VOLUME], true),
    ] {
        let mut session = secured(&desktop, &code, &channel);
        let set = |session: &mut Session, target, level| {
            let message = Message::media_set_volume(target, level).unwrap();
            channel.received_frame(session.send(&message).unwrap())
        };
        assert!(set(&mut session, 5, 9).is_empty());
        let welcome = Message::welcome(features.into_iter().map(String::from).collect()).unwrap();
        let steps = channel.received_frame(session.send(&welcome).unwrap());
        let told = received(&mut session, &steps)
            .into_iter()
            .any(|message| matches!(message, Message::MediaVolume { .. }));
        assert_eq!(told, agreed);
        if !agreed {
            assert!(set(&mut session, 5, 9).is_empty());
            assert!(channel.set_media_volume(volume(5, 7)).is_empty());
            channel.set_media_volume(volume(5, 6));
            continue;
        }
        assert!(set(&mut session, 4, 9).is_empty());
        assert!(set(&mut session, 5, 16).is_empty());
        for level in [0, 9, 15] {
            assert_eq!(
                set(&mut session, 5, level),
                vec![Step::SetMediaVolume { session: 5, level }]
            );
        }
        assert!(channel.set_media_volume(volume(5, 6)).is_empty());
        assert!(matches!(
            received(&mut session, &channel.set_media_volume(volume(5, 9))).as_slice(),
            [Message::MediaVolume { volume: Some(now), .. }] if now.level == 9 && now.max == 15
        ));
        received(&mut session, &channel.set_media(Some(playing(6))));
        assert!(set(&mut session, 5, 3).is_empty());
        assert!(set(&mut session, 6, 3).is_empty());
        received(&mut session, &channel.set_media_volume(volume(6, 3)));
        assert_eq!(set(&mut session, 6, 4).len(), 1);
        assert!(matches!(
            received(&mut session, &channel.set_media_volume(volume(6, 16))).as_slice(),
            [Message::MediaVolume { volume: None, .. }]
        ));
        assert!(set(&mut session, 6, 4).is_empty());
        received(&mut session, &channel.set_media_volume(volume(6, 3)));
        received(&mut session, &channel.set_media(None));
        assert!(set(&mut session, 6, 4).is_empty());
        received(&mut session, &channel.set_media(Some(playing(5))));
        received(&mut session, &channel.set_media_volume(volume(5, 6)));
        assert_eq!(channel.unacknowledged(), 0);
    }
}

#[test]
fn media_requires_negotiation_a_current_session_and_a_supported_action() {
    use tether_core::{MEDIA, MediaAction, MediaState};

    let (desktop, code, channel) = setup();
    let state = MediaState {
        session: 5,
        title: "Track".into(),
        artist: "Artist".into(),
        app: "Player".into(),
        playing: true,
        actions: vec![MediaAction::Pause],
        artwork: None,
    };
    assert!(channel.set_media(Some(state.clone())).is_empty());
    for negotiate in [true, false, true] {
        let mut session = secured(&desktop, &code, &channel);
        let pause = Message::media_control(5, MediaAction::Pause).unwrap();
        assert!(
            channel
                .received_frame(session.send(&pause).unwrap())
                .is_empty()
        );
        let welcome = Message::welcome(if negotiate {
            vec![MEDIA.into()]
        } else {
            vec![DND.into()]
        })
        .unwrap();
        let steps = channel.received_frame(session.send(&welcome).unwrap());
        let messages = received(&mut session, &steps);
        if !negotiate {
            assert!(
                !messages
                    .iter()
                    .any(|m| matches!(m, Message::MediaState { .. }))
            );
            assert!(
                channel
                    .received_frame(session.send(&pause).unwrap())
                    .is_empty()
            );
            continue;
        }
        assert!(
            matches!(messages.as_slice(),[Message::MediaState{state:Some(current),..}] if current == &state)
        );
        assert!(channel.set_media(Some(state.clone())).is_empty());
        for denied in [
            Message::media_control(4, MediaAction::Pause).unwrap(),
            Message::media_control(5, MediaAction::Next).unwrap(),
        ] {
            assert!(
                channel
                    .received_frame(session.send(&denied).unwrap())
                    .is_empty()
            );
        }
        assert_eq!(
            channel.received_frame(session.send(&pause).unwrap()),
            vec![Step::MediaControl {
                session: 5,
                action: MediaAction::Pause
            }]
        );
        assert!(matches!(
            received(&mut session, &channel.set_media(None)).as_slice(),
            [Message::MediaState { state: None, .. }]
        ));
        assert!(
            channel
                .received_frame(session.send(&pause).unwrap())
                .is_empty()
        );
        assert_eq!(channel.set_media(Some(state.clone())).len(), 1);
        assert_eq!(channel.unacknowledged(), 0);
    }
}

#[test]
fn the_bigger_player_needs_negotiation_and_follows_the_current_track() {
    use tether_core::{MEDIA, MEDIA_PLAYER, MediaProgress, MediaState};

    let (desktop, code, channel) = setup();
    let track = |title: &str, session| MediaState {
        session,
        title: title.into(),
        artist: "Artist".into(),
        app: "Player".into(),
        playing: false,
        actions: Vec::new(),
        artwork: None,
    };
    let progress = MediaProgress {
        session: 5,
        position: 84_000,
        duration: Some(238_000),
        live: false,
        rate: 0,
        can_seek: true,
    };
    let cover = b"\xff\xd8cover".to_vec();
    assert!(channel.set_media_progress(Some(progress)).is_empty());
    channel.set_media(Some(track("One", 5)));
    channel.set_media_progress(Some(progress));
    channel.set_media_cover(5, Some(cover.clone()));
    for features in [
        vec![MEDIA],
        vec![MEDIA_PLAYER],
        vec![DND],
        vec![MEDIA, MEDIA_PLAYER],
    ] {
        let mut session = secured(&desktop, &code, &channel);
        let seek = |session: &mut tether_core::Session, player, position| {
            let message = Message::media_seek(player, position).unwrap();
            channel.received_frame(session.send(&message).unwrap())
        };
        assert!(seek(&mut session, 5, 1).is_empty());
        let names = features.iter().map(ToString::to_string).collect();
        let welcome = Message::welcome(names).unwrap();
        let steps = channel.received_frame(session.send(&welcome).unwrap());
        let messages = received(&mut session, &steps);
        if features.len() == 1 {
            assert!(!messages.iter().any(|message| matches!(
                message,
                Message::MediaProgress { .. } | Message::MediaCover { .. }
            )));
            assert!(seek(&mut session, 5, 1).is_empty());
            continue;
        }
        assert!(matches!(
            messages.as_slice(),
            [
                Message::MediaState { .. },
                Message::MediaProgress { progress: Some(sent), .. },
                Message::MediaCover { session: 5, .. },
            ] if *sent == progress
        ));
        assert_eq!(messages[2].media_cover_data(), Some(cover.clone()));

        assert!(seek(&mut session, 4, 1).is_empty());
        assert!(seek(&mut session, 5, 238_001).is_empty());
        assert_eq!(
            seek(&mut session, 5, 120_000),
            vec![Step::MediaSeek {
                session: 5,
                position: 120_000
            }]
        );

        assert!(channel.set_media_progress(Some(progress)).is_empty());
        let jumped = MediaProgress {
            position: 120_000,
            ..progress
        };
        assert_eq!(channel.set_media_progress(Some(jumped)).len(), 1);
        let fixed = MediaProgress {
            can_seek: false,
            ..jumped
        };
        assert_eq!(channel.set_media_progress(Some(fixed)).len(), 1);
        assert!(seek(&mut session, 5, 1).is_empty());

        assert!(channel.set_media_cover(5, Some(cover.clone())).is_empty());
        assert!(channel.set_media_cover(6, None).is_empty());
        channel.set_media(Some(track("Two", 5)));
        assert_eq!(channel.set_media_cover(5, Some(cover.clone())).len(), 1);

        assert_eq!(channel.set_media_progress(Some(jumped)).len(), 1);
        channel.set_media(Some(track("Two", 6)));
        assert!(seek(&mut session, 5, 1).is_empty());
        assert!(channel.set_media_progress(Some(jumped)).is_empty());
        assert_eq!(channel.unacknowledged(), 0);
    }
}

#[test]
fn a_playing_position_keeps_moving_until_a_desktop_arrives() {
    use tether_core::{MEDIA, MEDIA_PLAYER, MediaProgress, MediaState};

    let (desktop, code, channel) = setup();
    channel.set_media(Some(MediaState {
        session: 1,
        title: "Track".into(),
        artist: String::new(),
        app: "Player".into(),
        playing: true,
        actions: Vec::new(),
        artwork: None,
    }));
    let progress = MediaProgress {
        session: 1,
        position: 1_000,
        duration: Some(600_000),
        live: false,
        rate: 1_600,
        can_seek: false,
    };
    channel.set_media_progress(Some(progress));
    std::thread::sleep(std::time::Duration::from_millis(50));
    let mut session = secured(&desktop, &code, &channel);
    let welcome = Message::welcome(vec![MEDIA.into(), MEDIA_PLAYER.into()]).unwrap();
    let steps = channel.received_frame(session.send(&welcome).unwrap());
    let sent = received(&mut session, &steps)
        .into_iter()
        .find_map(|message| match message {
            Message::MediaProgress { progress, .. } => progress,
            _ => None,
        })
        .unwrap();
    assert!(sent.position >= 1_800, "{}", sent.position);
}

const ALLOWED: FindState = FindState {
    ring: true,
    ringing: false,
    location: true,
};

const FIX: LocationFix = LocationFix {
    latitude_e7: 515_000_000,
    longitude_e7: -1_200_000,
    accuracy: 25,
    time: 1_700_000_000_000,
};

fn welcomed(session: &mut tether_core::Session, channel: &PhoneChannel) -> Vec<Message> {
    let welcome = Message::welcome(vec![RING.into(), LOCATION.into()]).unwrap();
    let steps = channel.received_frame(session.send(&welcome).unwrap());
    received(session, &steps)
}

fn find_states(messages: &[Message]) -> Vec<(bool, bool, bool)> {
    messages
        .iter()
        .filter_map(|message| match message {
            Message::PhoneFind {
                ring,
                ringing,
                location,
                ..
            } => Some((*ring, *ringing, *location)),
            _ => None,
        })
        .collect()
}

fn fixes(messages: &[Message]) -> Vec<Option<LocationFix>> {
    messages
        .iter()
        .filter_map(|message| match message {
            Message::PhoneLocation { fix, .. } => Some(*fix),
            _ => None,
        })
        .collect()
}

#[test]
fn ring_and_locate_are_refused_from_a_desktop_that_did_not_negotiate_them() {
    let (desktop, code, channel) = setup();
    for command in [
        Message::phone_ring(true).unwrap(),
        Message::phone_ring(false).unwrap(),
        Message::phone_locate().unwrap(),
    ] {
        let mut session = secured(&desktop, &code, &channel);
        channel.set_find(ALLOWED);
        assert_eq!(
            channel.received_frame(session.send(&command).unwrap()),
            vec![Step::Reconnect]
        );
    }
}

#[test]
fn negotiation_does_not_carry_over_to_the_next_connection() {
    let (desktop, code, channel) = setup();
    channel.set_find(ALLOWED);
    let mut session = secured(&desktop, &code, &channel);
    welcomed(&mut session, &channel);
    let mut next = secured(&desktop, &code, &channel);
    let ring = Message::phone_ring(true).unwrap();
    assert_eq!(
        channel.received_frame(next.send(&ring).unwrap()),
        vec![Step::Reconnect]
    );
}

#[test]
fn a_switched_off_phone_neither_rings_nor_reveals_where_it_is() {
    let (desktop, code, channel) = setup();
    let mut session = secured(&desktop, &code, &channel);
    let messages = welcomed(&mut session, &channel);
    assert_eq!(find_states(&messages), vec![(false, false, false)]);
    let ring = Message::phone_ring(true).unwrap();
    assert!(
        channel
            .received_frame(session.send(&ring).unwrap())
            .is_empty()
    );
    let locate = Message::phone_locate().unwrap();
    let steps = channel.received_frame(session.send(&locate).unwrap());
    assert!(!steps.iter().any(|step| matches!(step, Step::Locate { .. })));
    assert_eq!(fixes(&received(&mut session, &steps)), vec![None]);
    assert!(
        channel
            .located(locate.id().as_str().into(), Some(FIX))
            .is_empty()
    );
}

#[test]
fn an_allowed_phone_rings_and_answers_each_locate_once() {
    let (desktop, code, channel) = setup();
    let mut session = secured(&desktop, &code, &channel);
    welcomed(&mut session, &channel);
    let steps = channel.set_find(ALLOWED);
    assert_eq!(
        find_states(&received(&mut session, &steps)),
        vec![(true, false, true)]
    );
    assert!(channel.set_find(ALLOWED).is_empty());

    for ring in [true, false] {
        let command = Message::phone_ring(ring).unwrap();
        assert_eq!(
            channel.received_frame(session.send(&command).unwrap()),
            vec![Step::Ring { ring }]
        );
    }

    let locate = Message::phone_locate().unwrap();
    let request = locate.id().as_str().to_owned();
    assert_eq!(
        channel.received_frame(session.send(&locate).unwrap()),
        vec![Step::Locate {
            request: request.clone()
        }]
    );
    assert!(channel.located("0".repeat(32), Some(FIX)).is_empty());
    let steps = channel.located(request.clone(), Some(FIX));
    assert_eq!(fixes(&received(&mut session, &steps)), vec![Some(FIX)]);
    assert!(channel.located(request, Some(FIX)).is_empty());
}

#[test]
fn switching_location_off_discards_a_pending_answer_and_still_lets_ringing_stop() {
    let (desktop, code, channel) = setup();
    let mut session = secured(&desktop, &code, &channel);
    welcomed(&mut session, &channel);
    let steps = channel.set_find(ALLOWED);
    received(&mut session, &steps);

    let locate = Message::phone_locate().unwrap();
    channel.received_frame(session.send(&locate).unwrap());
    let steps = channel.set_find(FindState::default());
    received(&mut session, &steps);
    let steps = channel.located(locate.id().as_str().into(), Some(FIX));
    assert_eq!(fixes(&received(&mut session, &steps)), vec![None]);

    let stop = Message::phone_ring(false).unwrap();
    assert_eq!(
        channel.received_frame(session.send(&stop).unwrap()),
        vec![Step::Ring { ring: false }]
    );
}

#[test]
fn a_location_outside_the_globe_is_not_sent() {
    let (desktop, code, channel) = setup();
    let mut session = secured(&desktop, &code, &channel);
    welcomed(&mut session, &channel);
    let steps = channel.set_find(ALLOWED);
    received(&mut session, &steps);
    let locate = Message::phone_locate().unwrap();
    channel.received_frame(session.send(&locate).unwrap());
    let steps = channel.located(
        locate.id().as_str().into(),
        Some(LocationFix {
            latitude_e7: i32::MAX,
            ..FIX
        }),
    );
    assert_eq!(fixes(&received(&mut session, &steps)), vec![None]);
}

fn dnd_states(messages: &[Message]) -> Vec<DndState> {
    messages
        .iter()
        .filter_map(|message| match message {
            Message::DndState {
                available,
                on,
                can_turn_off,
                ..
            } => Some(DndState {
                available: *available,
                on: *on,
                can_turn_off: *can_turn_off,
            }),
            _ => None,
        })
        .collect()
}

fn welcome_dnd(session: &mut tether_core::Session, channel: &PhoneChannel) -> Vec<Message> {
    let welcome = Message::welcome(vec![DND.into()]).unwrap();
    let steps = channel.received_frame(session.send(&welcome).unwrap());
    received(session, &steps)
}

#[test]
fn dnd_set_is_refused_without_negotiation_and_does_not_carry_over() {
    let (desktop, code, channel) = setup();
    let available = DndState {
        available: true,
        on: false,
        can_turn_off: false,
    };
    channel.set_dnd(available);

    for on in [true, false] {
        let mut session = secured(&desktop, &code, &channel);
        let command = Message::dnd_set(on).unwrap();
        assert_eq!(
            channel.received_frame(session.send(&command).unwrap()),
            vec![Step::Reconnect]
        );
    }

    let mut session = secured(&desktop, &code, &channel);
    let initial = welcome_dnd(&mut session, &channel);
    assert_eq!(dnd_states(&initial), vec![available]);

    let mut next = secured(&desktop, &code, &channel);
    let command = Message::dnd_set(true).unwrap();
    assert_eq!(
        channel.received_frame(next.send(&command).unwrap()),
        vec![Step::Reconnect]
    );
}

#[test]
fn dnd_state_is_omitted_without_feature_and_skips_unacknowledged() {
    let (desktop, code, channel) = setup();
    let state = DndState {
        available: true,
        on: true,
        can_turn_off: true,
    };
    assert!(channel.set_dnd(state).is_empty());

    let mut session = secured(&desktop, &code, &channel);
    let welcome = Message::welcome(vec![RING.into()]).unwrap();
    let steps = channel.received_frame(session.send(&welcome).unwrap());
    assert!(dnd_states(&received(&mut session, &steps)).is_empty());
    assert!(channel.set_dnd(DndState::default()).is_empty());

    let mut next = secured(&desktop, &code, &channel);
    let initial = welcome_dnd(&mut next, &channel);
    assert_eq!(dnd_states(&initial), vec![DndState::default()]);
    let updated = received(&mut next, &channel.set_dnd(state));
    assert_eq!(dnd_states(&updated), vec![state]);
    assert!(channel.set_dnd(state).is_empty());
    assert_eq!(channel.unacknowledged(), 0);
}

#[test]
fn dnd_commands_enforce_availability_and_manual_dnd_rules() {
    let (desktop, code, channel) = setup();
    let mut session = secured(&desktop, &code, &channel);
    welcome_dnd(&mut session, &channel);

    for on in [true, false] {
        let command = Message::dnd_set(on).unwrap();
        assert!(
            channel
                .received_frame(session.send(&command).unwrap())
                .is_empty()
        );
    }

    let available_off = DndState {
        available: true,
        on: false,
        can_turn_off: false,
    };
    received(&mut session, &channel.set_dnd(available_off));
    let turn_on = Message::dnd_set(true).unwrap();
    assert_eq!(
        channel.received_frame(session.send(&turn_on).unwrap()),
        vec![Step::SetDnd { on: true }]
    );

    let tethered_on = DndState {
        available: true,
        on: true,
        can_turn_off: true,
    };
    received(&mut session, &channel.set_dnd(tethered_on));
    let turn_off = Message::dnd_set(false).unwrap();
    assert_eq!(
        channel.received_frame(session.send(&turn_off).unwrap()),
        vec![Step::SetDnd { on: false }]
    );

    let manual_on = DndState {
        available: true,
        on: true,
        can_turn_off: false,
    };
    received(&mut session, &channel.set_dnd(manual_on));
    let refused_off = Message::dnd_set(false).unwrap();
    assert!(
        channel
            .received_frame(session.send(&refused_off).unwrap())
            .is_empty()
    );
}

fn screen_states(messages: &[Message]) -> Vec<ScreenState> {
    messages
        .iter()
        .filter_map(|message| match message {
            Message::ScreenState {
                allowed,
                status,
                can_control,
                width,
                height,
                ..
            } => Some(ScreenState {
                allowed: *allowed,
                status: *status,
                can_control: *can_control,
                width: *width,
                height: *height,
            }),
            _ => None,
        })
        .collect()
}

fn welcome_screen(
    session: &mut tether_core::Session,
    channel: &PhoneChannel,
    with_control: bool,
) -> Vec<Message> {
    let mut features = vec![SCREEN.into()];
    if with_control {
        features.push(SCREEN_CONTROL.into());
    }
    let welcome = Message::welcome(features).unwrap();
    let steps = channel.received_frame(session.send(&welcome).unwrap());
    received(session, &steps)
}

#[test]
fn screen_commands_require_negotiation_and_do_not_carry_over() {
    let (desktop, code, channel) = setup();
    let mut session = secured(&desktop, &code, &channel);
    for command in [
        Message::screen_start().unwrap(),
        Message::screen_stop().unwrap(),
        Message::screen_control(ScreenControl::Home).unwrap(),
    ] {
        let mut s = secured(&desktop, &code, &channel);
        assert_eq!(
            channel.received_frame(s.send(&command).unwrap()),
            vec![Step::Reconnect]
        );
    }

    let only_control = Message::welcome(vec![SCREEN_CONTROL.into()]).unwrap();
    channel.received_frame(session.send(&only_control).unwrap());
    assert_eq!(
        channel.received_frame(
            session
                .send(&Message::screen_control(ScreenControl::Back).unwrap())
                .unwrap()
        ),
        vec![Step::Reconnect]
    );

    let mut view_only = secured(&desktop, &code, &channel);
    welcome_screen(&mut view_only, &channel, false);
    assert_eq!(
        channel.received_frame(
            view_only
                .send(&Message::screen_control(ScreenControl::Back).unwrap())
                .unwrap()
        ),
        vec![Step::Reconnect]
    );

    let mut next = secured(&desktop, &code, &channel);
    assert_eq!(
        channel.received_frame(next.send(&Message::screen_start().unwrap()).unwrap()),
        vec![Step::Reconnect]
    );
}

#[test]
fn screen_control_enforces_strict_dual_gate_and_skips_unacknowledged() {
    let (desktop, code, channel) = setup();
    let mut session = secured(&desktop, &code, &channel);
    assert_eq!(
        screen_states(&welcome_screen(&mut session, &channel, true)),
        vec![ScreenState::default()]
    );

    assert!(
        channel
            .received_frame(session.send(&Message::screen_start().unwrap()).unwrap())
            .is_empty()
    );
    assert!(
        channel
            .received_frame(
                session
                    .send(&Message::screen_control(ScreenControl::Back).unwrap())
                    .unwrap()
            )
            .is_empty()
    );

    let allowed_idle = ScreenState {
        allowed: true,
        status: ScreenStatus::Idle,
        can_control: false,
        width: 0,
        height: 0,
    };
    assert_eq!(
        screen_states(&received(&mut session, &channel.set_screen(allowed_idle))),
        vec![allowed_idle]
    );
    assert_eq!(
        channel.received_frame(session.send(&Message::screen_start().unwrap()).unwrap()),
        vec![Step::StartScreen]
    );
    assert!(
        channel
            .received_frame(
                session
                    .send(&Message::screen_control(ScreenControl::Back).unwrap())
                    .unwrap()
            )
            .is_empty()
    );

    let live_read_only = ScreenState {
        allowed: true,
        status: ScreenStatus::Live,
        can_control: false,
        width: 486,
        height: 1080,
    };
    received(&mut session, &channel.set_screen(live_read_only));
    assert!(
        channel
            .received_frame(
                session
                    .send(&Message::screen_control(ScreenControl::Home).unwrap())
                    .unwrap()
            )
            .is_empty()
    );

    let live_control = ScreenState {
        can_control: true,
        ..live_read_only
    };
    received(&mut session, &channel.set_screen(live_control));
    let tap = ScreenControl::Tap { x: 0.4, y: 0.6 };
    assert_eq!(
        channel.received_frame(
            session
                .send(&Message::screen_control(tap.clone()).unwrap())
                .unwrap()
        ),
        vec![Step::ScreenControl { control: tap }]
    );
    assert_eq!(
        channel.received_frame(session.send(&Message::screen_stop().unwrap()).unwrap()),
        vec![Step::StopScreen]
    );

    assert!(
        channel
            .set_screen(ScreenState {
                allowed: false,
                status: ScreenStatus::Live,
                can_control: false,
                width: 486,
                height: 1080,
            })
            .is_empty()
    );
    assert!(
        channel
            .set_screen(ScreenState {
                allowed: true,
                status: ScreenStatus::Idle,
                can_control: true,
                width: 0,
                height: 0,
            })
            .is_empty()
    );

    received(&mut session, &channel.set_screen(allowed_idle));
    assert!(
        channel
            .received_frame(
                session
                    .send(&Message::screen_control(ScreenControl::Recents).unwrap())
                    .unwrap()
            )
            .is_empty()
    );
    assert_eq!(channel.unacknowledged(), 0);
}

fn typed() -> [ScreenControl; 2] {
    [
        ScreenControl::Text { text: "hi".into() },
        ScreenControl::Key {
            key: ScreenKey::Enter,
            count: 1,
        },
    ]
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

fn agree(
    session: &mut tether_core::Session,
    channel: &PhoneChannel,
    features: &[&str],
) -> Vec<Message> {
    let features = features.iter().map(ToString::to_string).collect();
    let welcome = Message::welcome(features).unwrap();
    let steps = channel.received_frame(session.send(&welcome).unwrap());
    received(session, &steps)
}

fn control(
    session: &mut tether_core::Session,
    channel: &PhoneChannel,
    control: &ScreenControl,
) -> Vec<Step> {
    let message = Message::screen_control(control.clone()).unwrap();
    channel.received_frame(session.send(&message).unwrap())
}

#[test]
fn typing_is_announced_only_when_the_phone_can_type() {
    let (desktop, code, channel) = setup();
    let announced = |channel: &PhoneChannel| -> Vec<String> {
        let greeting = channel.received_text(PRESENT.into());
        let (pending, reply) =
            Responder::accept(&desktop, &code.psk, &code.channel, None, sent(&greeting)).unwrap();
        let steps = channel.received_frame(reply);
        let (mut session, _, hello) = pending.confirm(sent(&steps)).unwrap();
        std::iter::once(hello)
            .chain(received(&mut session, &steps[1..]))
            .flat_map(|message| match message {
                Message::Hello { features, .. } => features,
                other => panic!("not a hello: {other:?}"),
            })
            .collect()
    };
    assert!(!announced(&channel).contains(&SCREEN_TYPING.to_string()));
    channel.offer_typing(true);
    assert!(announced(&channel).contains(&SCREEN_TYPING.to_string()));
}

#[test]
fn typing_that_was_not_agreed_ends_the_session() {
    let (desktop, code, channel) = setup();
    channel.set_screen(live_with_control());
    for (offered, agreed) in [
        (true, &[][..]),
        (true, &[SCREEN, SCREEN_CONTROL][..]),
        (true, &[SCREEN, SCREEN_TYPING][..]),
        (true, &[SCREEN_TYPING][..]),
        (false, &[SCREEN, SCREEN_CONTROL, SCREEN_TYPING][..]),
    ] {
        channel.offer_typing(offered);
        for typed in typed() {
            let mut session = secured(&desktop, &code, &channel);
            agree(&mut session, &channel, agreed);
            assert_eq!(
                control(&mut session, &channel, &typed),
                vec![Step::Reconnect],
                "{offered} {agreed:?}"
            );
        }
    }

    channel.offer_typing(true);
    let mut session = secured(&desktop, &code, &channel);
    agree(
        &mut session,
        &channel,
        &[SCREEN, SCREEN_CONTROL, SCREEN_TYPING],
    );
    assert_eq!(control(&mut session, &channel, &typed()[0]).len(), 1);
    let mut next = secured(&desktop, &code, &channel);
    agree(&mut next, &channel, &[SCREEN, SCREEN_CONTROL]);
    assert_eq!(
        control(&mut next, &channel, &typed()[0]),
        vec![Step::Reconnect]
    );
}

#[test]
fn typing_needs_live_sharing_and_control() {
    let (desktop, code, channel) = setup();
    channel.offer_typing(true);
    let mut session = secured(&desktop, &code, &channel);
    agree(&mut session, &channel, &[SCREEN, SCREEN_CONTROL]);
    agree(&mut session, &channel, &[SCREEN_TYPING]);

    let live = live_with_control();
    for refused in [
        ScreenState::default(),
        ScreenState {
            allowed: true,
            ..ScreenState::default()
        },
        ScreenState {
            can_control: false,
            ..live
        },
    ] {
        received(&mut session, &channel.set_screen(refused));
        for typed in typed() {
            assert!(control(&mut session, &channel, &typed).is_empty());
        }
    }

    received(&mut session, &channel.set_screen(live));
    for typed in typed() {
        assert_eq!(
            control(&mut session, &channel, &typed),
            vec![Step::ScreenControl { control: typed }]
        );
    }
    assert_eq!(channel.unacknowledged(), 0);
}

#[test]
fn screen_frames_chunk_without_touching_unacknowledged_and_drop_invalid() {
    let (desktop, code, channel) = setup();
    let mut session = secured(&desktop, &code, &channel);
    welcome_screen(&mut session, &channel, false);

    let mut jpeg = vec![0x55u8; MAX_SCREEN_CHUNK * 2 + 123];
    jpeg[0] = 0xff;
    jpeg[1] = 0xd8;

    assert!(
        channel
            .send_screen_frame(1, 486, 1080, jpeg.clone())
            .is_empty()
    );

    let live = ScreenState {
        allowed: true,
        status: ScreenStatus::Live,
        can_control: false,
        width: 486,
        height: 1080,
    };
    received(&mut session, &channel.set_screen(live));

    let note_steps = channel.notify(note());
    received(&mut session, &note_steps);
    assert_eq!(channel.unacknowledged(), 1);

    let frame_steps = channel.send_screen_frame(9, 486, 1080, jpeg.clone());
    assert_eq!(frame_steps.len(), 3);
    let messages = received(&mut session, &frame_steps);
    let mut reassembled = Vec::new();
    for (idx, message) in messages.iter().enumerate() {
        let Message::ScreenFrame {
            frame_id,
            chunk,
            total,
            width,
            height,
            data,
            ..
        } = message
        else {
            panic!("expected screen.frame, got {message:?}");
        };
        assert_eq!(*frame_id, 9);
        assert_eq!(*chunk, idx as u16);
        assert_eq!(*total, 3);
        assert_eq!((*width, *height), (486, 1080));
        reassembled.extend_from_slice(&Message::screen_chunk_bytes(data, *chunk).unwrap());
    }
    assert_eq!(reassembled, jpeg);
    assert_eq!(channel.unacknowledged(), 1);

    let mut oversized = vec![0u8; MAX_SCREEN_FRAME_BYTES + 1];
    oversized[0] = 0xff;
    oversized[1] = 0xd8;
    assert!(
        channel
            .send_screen_frame(10, 486, 1080, oversized)
            .is_empty()
    );
    assert!(
        channel
            .send_screen_frame(11, 486, 1080, b"nope".to_vec())
            .is_empty()
    );
    assert!(channel.send_screen_frame(12, 1, 1080, jpeg).is_empty());
}

fn welcome_share(session: &mut tether_core::Session, channel: &PhoneChannel) -> Vec<Message> {
    let welcome = Message::welcome(vec![SHARE_TEXT.into()]).unwrap();
    let steps = channel.received_frame(session.send(&welcome).unwrap());
    received(session, &steps)
}

fn receive_states(messages: &[Message]) -> Vec<bool> {
    messages
        .iter()
        .filter_map(|message| match message {
            Message::TextState { receive, .. } => Some(*receive),
            _ => None,
        })
        .collect()
}

fn receipts(messages: &[Message]) -> Vec<bool> {
    messages
        .iter()
        .filter_map(|message| match message {
            Message::TextReceived { accepted, .. } => Some(*accepted),
            _ => None,
        })
        .collect()
}

const OLDER_DESKTOPS_KNOW: [&str; 16] = [
    "icons",
    "calls",
    "colors",
    "phone-status",
    "dismiss",
    "notification-pull",
    "reply",
    "ring",
    "location",
    "media",
    "dnd",
    "screen",
    "screen-control",
    "share-text",
    "photos",
    "call-control",
];

#[test]
fn the_first_hello_still_fits_an_older_desktop() {
    let (desktop, code, channel) = setup();
    let greeting = channel.received_text(PRESENT.into());
    let (pending, reply) =
        Responder::accept(&desktop, &code.psk, &code.channel, None, sent(&greeting)).unwrap();
    let steps = channel.received_frame(reply);
    let (_, _, hello) = pending.confirm(sent(&steps)).unwrap();
    let Message::Hello { features, .. } = hello else {
        panic!("expected a hello");
    };
    assert_eq!(features, OLDER_DESKTOPS_KNOW);
}

#[test]
fn names_past_the_sixteenth_go_into_another_hello() {
    let mut names = OLDER_DESKTOPS_KNOW.to_vec();
    let split = |names: &[&str]| -> Vec<Vec<String>> {
        Message::hellos(names)
            .unwrap()
            .into_iter()
            .map(|hello| match hello {
                Message::Hello { features, .. } => features,
                other => panic!("not a hello: {other:?}"),
            })
            .collect()
    };
    assert_eq!(split(&[]), vec![Vec::<String>::new()]);
    assert_eq!(split(&names), vec![OLDER_DESKTOPS_KNOW.to_vec()]);
    names.extend(["later", "latest"]);
    assert_eq!(
        split(&names),
        vec![OLDER_DESKTOPS_KNOW.to_vec(), vec!["later", "latest"]]
    );
}

#[test]
fn a_later_welcome_adds_to_what_was_agreed_and_repeats_nothing() {
    let (desktop, code, channel) = setup();
    channel.set_colors(vec![1]);
    channel.set_text_receive(true);
    let mut session = secured(&desktop, &code, &channel);
    let mut welcome = |names: &[&str]| {
        let names = names.iter().map(ToString::to_string).collect();
        let frame = session.send(&Message::welcome(names).unwrap()).unwrap();
        let answer = channel.received_frame(frame);
        received(&mut session, &answer)
    };
    assert!(matches!(
        welcome(&[COLORS]).as_slice(),
        [Message::PhoneColors { .. }]
    ));
    assert!(matches!(
        welcome(&[SHARE_TEXT, COLORS, "unknown"]).as_slice(),
        [Message::TextState { receive: true, .. }]
    ));
    assert!(welcome(&[]).is_empty());
    assert_eq!(channel.set_colors(vec![2]).len(), 1);
    assert_eq!(channel.share_text(1, "hello".into()).len(), 1);

    secured(&desktop, &code, &channel);
    assert!(channel.set_colors(vec![3]).is_empty());
    assert!(channel.share_text(2, "hello".into()).is_empty());
}

#[test]
fn text_needs_negotiation_on_each_connection() {
    let (desktop, code, channel) = setup();
    channel.set_text_receive(true);
    let mut session = secured(&desktop, &code, &channel);
    assert!(channel.share_text(1, "hello".into()).is_empty());
    let text = Message::text_send("https://example.com".into()).unwrap();
    assert_eq!(
        channel.received_frame(session.send(&text).unwrap()),
        vec![Step::Reconnect]
    );
    let mut session = secured(&desktop, &code, &channel);
    welcome_share(&mut session, &channel);
    let mut next = secured(&desktop, &code, &channel);
    assert!(channel.share_text(2, "hello".into()).is_empty());
    assert_eq!(
        channel.received_frame(next.send(&text).unwrap()),
        vec![Step::Reconnect]
    );
}

#[test]
fn a_switched_off_phone_shows_nothing_a_pc_sends() {
    let (desktop, code, channel) = setup();
    let mut session = secured(&desktop, &code, &channel);
    assert_eq!(
        receive_states(&welcome_share(&mut session, &channel)),
        vec![false]
    );
    let text = Message::text_send("hello".into()).unwrap();
    let steps = channel.received_frame(session.send(&text).unwrap());
    assert!(steps.iter().all(|step| matches!(step, Step::Send { .. })));
    assert_eq!(receipts(&received(&mut session, &steps)), vec![false]);
}

#[test]
fn an_allowed_phone_shows_text_and_answers_once() {
    let (desktop, code, channel) = setup();
    let mut session = secured(&desktop, &code, &channel);
    welcome_share(&mut session, &channel);
    let states = received(&mut session, &channel.set_text_receive(true));
    assert_eq!(receive_states(&states), vec![true]);
    let text = Message::text_send("hello".into()).unwrap();
    let steps = channel.received_frame(session.send(&text).unwrap());
    let request = text.id().as_str().to_owned();
    assert_eq!(
        steps,
        vec![Step::ShowText {
            request: request.clone(),
            text: "hello".into()
        }]
    );
    let answer = channel.text_shown(request.clone(), true);
    assert_eq!(receipts(&received(&mut session, &answer)), vec![true]);
    assert!(channel.text_shown(request, true).is_empty());

    let late = Message::text_send("too late".into()).unwrap();
    channel.received_frame(session.send(&late).unwrap());
    received(&mut session, &channel.set_text_receive(false));
    assert!(
        channel
            .text_shown(late.id().as_str().into(), true)
            .is_empty()
    );
}

#[test]
fn shared_text_is_confirmed_once_and_never_resent() {
    let (desktop, code, channel) = setup();
    let mut session = secured(&desktop, &code, &channel);
    welcome_share(&mut session, &channel);
    assert!(channel.share_text(1, "   ".into()).is_empty());
    assert!(channel.share_text(1, "x".repeat(8193)).is_empty());
    let steps = channel.share_text(7, "https://example.com".into());
    let [Message::TextShared { id, text }] = &received(&mut session, &steps)[..] else {
        panic!("expected the shared text");
    };
    assert_eq!(text, "https://example.com");
    assert_eq!(channel.unacknowledged(), 0);
    let ack = Message::ack(id.clone()).unwrap();
    assert_eq!(
        channel.received_frame(session.send(&ack).unwrap()),
        vec![Step::TextDelivered { token: 7 }]
    );
    let again = Message::ack(id.clone()).unwrap();
    assert!(
        channel
            .received_frame(session.send(&again).unwrap())
            .is_empty()
    );
}

fn ringing(call: u32) -> CallState {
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

fn welcome_calls(session: &mut tether_core::Session, channel: &PhoneChannel) -> Vec<CallState> {
    let welcome = Message::welcome(vec![CALL_CONTROL.into()]).unwrap();
    let steps = channel.received_frame(session.send(&welcome).unwrap());
    call_states(&received(session, &steps))
}

fn call_states(messages: &[Message]) -> Vec<CallState> {
    messages
        .iter()
        .filter_map(|message| match message {
            Message::CallState { state, .. } => Some(state.clone()),
            _ => None,
        })
        .collect()
}

fn asked(
    session: &mut tether_core::Session,
    channel: &PhoneChannel,
    call: u32,
    action: CallAction,
) -> Vec<Step> {
    let command = Message::call_control(call, action).unwrap();
    channel.received_frame(session.send(&command).unwrap())
}

#[test]
fn call_control_is_refused_without_negotiation_and_does_not_carry_over() {
    let (desktop, code, channel) = setup();
    assert!(channel.set_call(ringing(1)).is_empty());

    for action in [CallAction::Decline, CallAction::Silence] {
        let mut session = secured(&desktop, &code, &channel);
        assert_eq!(
            asked(&mut session, &channel, 1, action),
            vec![Step::Reconnect]
        );
    }

    let mut session = secured(&desktop, &code, &channel);
    let welcome = Message::welcome(vec![RING.into()]).unwrap();
    let steps = channel.received_frame(session.send(&welcome).unwrap());
    assert!(call_states(&received(&mut session, &steps)).is_empty());
    assert!(channel.set_call(ringing(2)).is_empty());

    let mut session = secured(&desktop, &code, &channel);
    assert_eq!(welcome_calls(&mut session, &channel), vec![ringing(2)]);
    let mut next = secured(&desktop, &code, &channel);
    assert_eq!(
        asked(&mut next, &channel, 2, CallAction::Decline),
        vec![Step::Reconnect]
    );
}

#[test]
fn only_the_ringing_call_can_be_declined_or_silenced() {
    let (desktop, code, channel) = setup();
    let mut session = secured(&desktop, &code, &channel);
    assert_eq!(
        welcome_calls(&mut session, &channel),
        vec![CallState::default()]
    );

    assert!(asked(&mut session, &channel, 1, CallAction::Decline).is_empty());
    assert_eq!(
        call_states(&received(&mut session, &channel.set_call(ringing(4)))),
        vec![ringing(4)]
    );
    assert!(channel.set_call(ringing(4)).is_empty());
    assert!(asked(&mut session, &channel, 3, CallAction::Decline).is_empty());
    for action in [CallAction::Decline, CallAction::Silence] {
        assert_eq!(
            asked(&mut session, &channel, 4, action),
            vec![Step::CallControl { call: 4, action }]
        );
    }

    let mut limited = ringing(5);
    if let Some(incoming) = &mut limited.incoming {
        incoming.can_decline = false;
        incoming.silenced = true;
    }
    received(&mut session, &channel.set_call(limited));
    assert!(asked(&mut session, &channel, 5, CallAction::Decline).is_empty());
    assert!(asked(&mut session, &channel, 5, CallAction::Silence).is_empty());

    received(
        &mut session,
        &channel.set_call(CallState {
            available: true,
            incoming: None,
        }),
    );
    assert!(asked(&mut session, &channel, 5, CallAction::Silence).is_empty());
    assert_eq!(channel.unacknowledged(), 0);
}

#[test]
fn a_switched_off_phone_names_no_caller_and_obeys_nothing() {
    let (desktop, code, channel) = setup();
    let mut session = secured(&desktop, &code, &channel);
    welcome_calls(&mut session, &channel);
    let off = CallState {
        available: false,
        ..ringing(9)
    };
    assert!(channel.set_call(off).is_empty());
    assert!(asked(&mut session, &channel, 9, CallAction::Decline).is_empty());
}

fn read(session: &mut tether_core::Session, steps: &[Step]) -> Vec<Message> {
    steps
        .iter()
        .map(|step| match step {
            Step::Send { frame } => session.receive(frame).unwrap(),
            other => panic!("not a message: {other:?}"),
        })
        .collect()
}

fn offered(messages: &[Message]) -> Vec<(&str, i64, bool)> {
    messages
        .iter()
        .map(|message| match message {
            Message::NotificationReplyable {
                key,
                time,
                replyable,
                ..
            } => (key.as_str(), *time, *replyable),
            other => panic!("not an offer: {other:?}"),
        })
        .collect()
}

fn answered(messages: &[Message]) -> (tether_core::MessageId, ReplyResult) {
    match messages {
        [Message::NotificationReplied { of, result, .. }] => (of.clone(), *result),
        other => panic!("not an answer: {other:?}"),
    }
}

#[test]
fn a_reply_needs_the_switch_negotiation_and_the_exact_notification() {
    let (desktop, code, channel) = setup();
    let mut session = secured(&desktop, &code, &channel);
    assert!(channel.set_replyable("k".into(), 1, true).is_empty());
    let reply = Message::notification_reply("k".into(), 1, "on my way".into()).unwrap();
    assert_eq!(
        channel.received_frame(session.send(&reply).unwrap()),
        vec![Step::Reconnect],
    );

    let mut session = secured(&desktop, &code, &channel);
    let welcome = Message::welcome(vec![REPLY.into()]).unwrap();
    assert!(
        channel
            .received_frame(session.send(&welcome).unwrap())
            .is_empty(),
        "nothing is offered while the switch is off"
    );
    let steps = channel.received_frame(session.send(&reply).unwrap());
    assert_eq!(
        answered(&read(&mut session, &steps)),
        (reply.id().clone(), ReplyResult::Off)
    );

    let steps = channel.allow_replies(true);
    assert_eq!(offered(&read(&mut session, &steps)), [("k", 1, true)]);
    assert!(channel.set_replyable("k".into(), 1, true).is_empty());

    for (key, time) in [("k", 2), ("other", 1)] {
        let stale = Message::notification_reply(key.into(), time, "hello".into()).unwrap();
        let steps = channel.received_frame(session.send(&stale).unwrap());
        assert_eq!(
            answered(&read(&mut session, &steps)),
            (stale.id().clone(), ReplyResult::Gone)
        );
    }

    let reply = Message::notification_reply("k".into(), 1, "on my way".into()).unwrap();
    let request = reply.id().as_str().to_owned();
    assert_eq!(
        channel.received_frame(session.send(&reply).unwrap()),
        vec![Step::Reply {
            request: request.clone(),
            key: "k".into(),
            time: 1,
            text: "on my way".into(),
        }]
    );
    assert!(
        channel
            .replied("0".repeat(32), ReplyResult::Sent)
            .is_empty()
    );
    let steps = channel.replied(request.clone(), ReplyResult::Sent);
    assert_eq!(
        answered(&read(&mut session, &steps)),
        (reply.id().clone(), ReplyResult::Sent)
    );
    assert!(channel.replied(request, ReplyResult::Sent).is_empty());

    let steps = channel.allow_replies(false);
    assert_eq!(offered(&read(&mut session, &steps)), [("k", 1, false)]);
    let steps = channel.allow_replies(true);
    read(&mut session, &steps);

    let steps = channel.remove("k".into());
    read(&mut session, &steps);
    let late = Message::notification_reply("k".into(), 1, "too late".into()).unwrap();
    let steps = channel.received_frame(session.send(&late).unwrap());
    assert_eq!(
        answered(&read(&mut session, &steps)),
        (late.id().clone(), ReplyResult::Gone)
    );
}

#[test]
fn offers_are_sent_again_to_each_new_session_that_asks() {
    let (desktop, code, channel) = setup();
    channel.allow_replies(true);
    channel.set_replyable("k".into(), 7, true);
    let welcome = Message::welcome(vec![REPLY.into()]).unwrap();
    for _ in 0..2 {
        let mut session = secured(&desktop, &code, &channel);
        let steps = channel.received_frame(session.send(&welcome).unwrap());
        assert_eq!(offered(&read(&mut session, &steps)), [("k", 7, true)]);
    }
}

fn photo_session(features: &[&str]) -> (std::sync::Arc<PhoneChannel>, tether_core::Session) {
    let (desktop, code, channel) = setup();
    let mut session = secured(&desktop, &code, &channel);
    let welcome =
        Message::welcome(features.iter().map(|feature| feature.to_string()).collect()).unwrap();
    let steps = channel.received_frame(session.send(&welcome).unwrap());
    received(&mut session, &steps);
    (channel, session)
}

#[test]
fn photo_requests_without_negotiation_end_the_session() {
    for request in [
        Message::photos_pull().unwrap(),
        Message::photos_get(1, 0, 1).unwrap(),
    ] {
        let (channel, mut session) = photo_session(&[]);
        assert!(channel.set_photos(true).is_empty());
        assert!(channel.photos_changed().is_empty());
        assert_eq!(
            channel.received_frame(session.send(&request).unwrap()),
            vec![Step::Reconnect]
        );
    }
}

#[test]
fn nothing_is_read_or_sent_while_photo_sharing_is_off() {
    let (channel, mut session) = photo_session(&[PHOTOS]);
    let pull = Message::photos_pull().unwrap();
    let steps = channel.received_frame(session.send(&pull).unwrap());
    assert!(matches!(
        received(&mut session, &steps).as_slice(),
        [Message::PhotosComplete {
            available: false,
            ..
        }]
    ));
    let get = Message::photos_get(1, 0, 1).unwrap();
    let steps = channel.received_frame(session.send(&get).unwrap());
    assert!(matches!(
        received(&mut session, &steps).as_slice(),
        [Message::PhotosFailed { .. }]
    ));
}

#[test]
fn turning_photo_sharing_off_drops_pending_and_cached_photos() {
    let (channel, mut session) = photo_session(&[PHOTOS]);
    let steps = channel.set_photos(true);
    assert!(matches!(
        received(&mut session, &steps).as_slice(),
        [Message::PhotosState {
            available: true,
            ..
        }]
    ));

    let pull = Message::photos_pull().unwrap();
    channel.received_frame(session.send(&pull).unwrap());
    let get = Message::photos_get(1, 0, 1).unwrap();
    channel.received_frame(session.send(&get).unwrap());
    received(&mut session, &channel.set_photos(false));
    assert!(
        channel
            .recent_photos(pull.id().as_str().into(), Some(Vec::new()))
            .is_empty()
    );
    assert!(
        channel
            .photo_data(get.id().as_str().into(), Some(vec![1]))
            .is_empty()
    );

    received(&mut session, &channel.set_photos(true));
    let get = Message::photos_get(1, 0, 1).unwrap();
    channel.received_frame(session.send(&get).unwrap());
    let steps = channel.photo_data(get.id().as_str().into(), Some(vec![7; PHOTO_CHUNK * 3]));
    assert_eq!(received(&mut session, &steps).len(), 1);
    received(&mut session, &channel.set_photos(false));
    received(&mut session, &channel.set_photos(true));
    let next = Message::photos_get(1, 1, 1).unwrap();
    assert_eq!(
        channel.received_frame(session.send(&next).unwrap()),
        vec![Step::ReadPhoto {
            request: next.id().as_str().into(),
            photo: 1
        }]
    );
}

#[test]
fn an_unreadable_or_oversized_photo_is_reported_as_failed() {
    let (channel, mut session) = photo_session(&[PHOTOS]);
    received(&mut session, &channel.set_photos(true));
    for data in [None, Some(Vec::new()), Some(vec![0; MAX_PHOTO_BYTES + 1])] {
        let get = Message::photos_get(1, 0, 1).unwrap();
        channel.received_frame(session.send(&get).unwrap());
        let steps = channel.photo_data(get.id().as_str().into(), data);
        assert!(matches!(
            received(&mut session, &steps).as_slice(),
            [Message::PhotosFailed { .. }]
        ));
    }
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

fn plays_video(session: &mut tether_core::Session, channel: &PhoneChannel) {
    let welcome = Message::welcome(vec![SCREEN.into(), SCREEN_VIDEO.into()]).unwrap();
    let steps = channel.received_frame(session.send(&welcome).unwrap());
    received(session, &steps);
}

#[test]
fn screen_video_needs_a_desktop_that_shows_the_screen_and_plays_video() {
    let (desktop, code, channel) = setup();
    channel.set_screen(LIVE);
    let send = || channel.send_screen_video(1, 720, 1600, true, video(64));

    let mut session = secured(&desktop, &code, &channel);
    assert!(!channel.desktop_plays_video());
    assert!(send().is_empty());

    welcome_screen(&mut session, &channel, true);
    assert!(!channel.desktop_plays_video());
    assert!(send().is_empty());

    let mut session = secured(&desktop, &code, &channel);
    let only_video = Message::welcome(vec![SCREEN_VIDEO.into()]).unwrap();
    channel.received_frame(session.send(&only_video).unwrap());
    assert!(!channel.desktop_plays_video());
    assert!(send().is_empty());

    let mut session = secured(&desktop, &code, &channel);
    plays_video(&mut session, &channel);
    assert!(channel.desktop_plays_video());
    assert_eq!(send().len(), 1);

    let mut next = secured(&desktop, &code, &channel);
    assert!(!channel.desktop_plays_video());
    welcome_screen(&mut next, &channel, false);
    assert!(send().is_empty());
}

#[test]
fn screen_video_is_split_in_order_and_never_waits_for_an_ack() {
    let (desktop, code, channel) = setup();
    let mut session = secured(&desktop, &code, &channel);
    plays_video(&mut session, &channel);
    let picture = video(MAX_SCREEN_CHUNK * 2 + 5);

    assert!(
        channel
            .send_screen_video(1, 720, 1600, true, picture.clone())
            .is_empty()
    );
    received(&mut session, &channel.set_screen(LIVE));

    let steps = channel.send_screen_video(1, 720, 1600, true, picture.clone());
    let mut joined = Vec::new();
    for (index, message) in received(&mut session, &steps).into_iter().enumerate() {
        let Message::ScreenVideo {
            frame_id: 1,
            chunk,
            total: 3,
            width: 720,
            height: 1600,
            key: true,
            data,
            ..
        } = message
        else {
            panic!("unexpected message {message:?}");
        };
        assert_eq!(chunk as usize, index);
        joined.extend(Message::video_chunk_bytes(&data, chunk).unwrap());
    }
    assert_eq!(joined, picture);
    assert_eq!(channel.unacknowledged(), 0);

    for (width, height, data) in [
        (720, 1600, Vec::new()),
        (720, 1600, b"\xff\xd8\xff\xe0".to_vec()),
        (720, 1600, video(MAX_SCREEN_FRAME_BYTES + 1)),
        (1, 1600, video(64)),
        (720, 4097, video(64)),
    ] {
        assert!(
            channel
                .send_screen_video(2, width, height, false, data)
                .is_empty()
        );
    }
    let last = channel.send_screen_video(3, 720, 1600, false, video(MAX_SCREEN_FRAME_BYTES));
    assert_eq!(received(&mut session, &last).len(), 8);
}

#[test]
fn sound_without_the_screen_goes_only_to_a_desktop_that_hears_it_while_it_plays() {
    let (desktop, code, channel) = setup();
    let send = || channel.send_sound(vec![vec![1, 2, 3], vec![4]]);
    assert!(channel.play_sound(true).is_empty());
    assert!(send().is_empty());

    let mut session = secured(&desktop, &code, &channel);
    assert!(send().is_empty());
    let told = agree(
        &mut session,
        &channel,
        &[SCREEN, SCREEN_VIDEO, SCREEN_SOUND],
    );
    assert!(
        !told
            .iter()
            .any(|message| matches!(message, Message::SoundPlaying { .. }))
    );
    assert!(!channel.desktop_hears_phone());
    assert!(send().is_empty());
    assert!(channel.play_sound(false).is_empty());

    let mut session = secured(&desktop, &code, &channel);
    assert!(agree(&mut session, &channel, &[PHONE_SOUND]).is_empty());
    assert!(channel.desktop_hears_phone());
    assert!(!channel.desktop_plays_sound());
    channel.allow_sound(true);
    channel.set_screen(LIVE);
    assert!(send().is_empty());
    channel.allow_sound(false);
    channel.set_screen(ScreenState::default());

    assert!(matches!(
        received(&mut session, &channel.play_sound(true)).as_slice(),
        [Message::SoundPlaying { playing: true, .. }]
    ));
    assert!(channel.play_sound(true).is_empty());
    assert!(matches!(
        received(&mut session, &send()).as_slice(),
        [Message::SoundPackets { packets, .. }] if packets.len() == 2
    ));
    assert_eq!(channel.unacknowledged(), 0);

    let mut session = secured(&desktop, &code, &channel);
    assert!(!channel.desktop_hears_phone());
    assert!(send().is_empty());
    assert!(matches!(
        agree(&mut session, &channel, &[PHONE_SOUND]).as_slice(),
        [Message::SoundPlaying { playing: true, .. }]
    ));
    assert_eq!(received(&mut session, &send()).len(), 1);

    assert!(matches!(
        received(&mut session, &channel.play_sound(false)).as_slice(),
        [Message::SoundPlaying { playing: false, .. }]
    ));
    assert!(channel.play_sound(false).is_empty());
    assert!(send().is_empty());
}

#[test]
fn sound_goes_only_to_a_desktop_that_plays_it_with_video_while_it_is_allowed_and_live() {
    let (desktop, code, channel) = setup();
    channel.set_screen(LIVE);
    assert!(channel.allow_sound(true).is_empty());
    let send = || channel.send_sound(vec![vec![1, 2, 3], vec![4]]);

    for missing in [
        &[SCREEN, SCREEN_VIDEO][..],
        &[SCREEN, SCREEN_SOUND],
        &[SCREEN_VIDEO, SCREEN_SOUND],
        &[SCREEN_SOUND],
    ] {
        let mut session = secured(&desktop, &code, &channel);
        assert!(send().is_empty());
        let told = agree(&mut session, &channel, missing);
        assert!(!channel.desktop_plays_sound(), "{missing:?}");
        assert!(!told.iter().any(|m| matches!(m, Message::SoundState { .. })));
        assert!(send().is_empty());
        assert!(channel.allow_sound(false).is_empty());
        assert!(channel.allow_sound(true).is_empty());
    }

    let mut session = secured(&desktop, &code, &channel);
    agree(&mut session, &channel, &[SCREEN]);
    let told = agree(&mut session, &channel, &[SCREEN_VIDEO, SCREEN_SOUND]);
    assert!(matches!(
        told.as_slice(),
        [Message::SoundState { allowed: true, .. }]
    ));
    assert!(channel.desktop_plays_sound());
    let sent = received(&mut session, &send());
    let [Message::SoundPackets { packets, .. }] = sent.as_slice() else {
        panic!("unexpected {sent:?}");
    };
    let packets: Vec<_> = packets
        .iter()
        .map(|packet| Message::sound_packet_bytes(packet).unwrap())
        .collect();
    assert_eq!(packets, [vec![1, 2, 3], vec![4]]);
    assert_eq!(channel.unacknowledged(), 0);

    assert!(matches!(
        received(&mut session, &channel.allow_sound(false)).as_slice(),
        [Message::SoundState { allowed: false, .. }]
    ));
    assert!(channel.allow_sound(false).is_empty());
    assert!(send().is_empty());
    received(&mut session, &channel.allow_sound(true));
    assert_eq!(received(&mut session, &send()).len(), 1);

    received(
        &mut session,
        &channel.set_screen(ScreenState {
            allowed: true,
            ..ScreenState::default()
        }),
    );
    assert!(send().is_empty());

    channel.set_screen(LIVE);
    secured(&desktop, &code, &channel);
    assert!(!channel.desktop_plays_sound());
    assert!(send().is_empty());
}

#[test]
fn screen_feedback_needs_negotiated_video_and_a_live_screen() {
    let (desktop, code, channel) = setup();
    for feedback in [
        Message::screen_seen(4).unwrap(),
        Message::screen_refresh().unwrap(),
    ] {
        let mut session = secured(&desktop, &code, &channel);
        welcome_screen(&mut session, &channel, true);
        assert_eq!(
            channel.received_frame(session.send(&feedback).unwrap()),
            vec![Step::Reconnect]
        );
    }

    let mut session = secured(&desktop, &code, &channel);
    plays_video(&mut session, &channel);
    let seen = Message::screen_seen(4).unwrap();
    let refresh = Message::screen_refresh().unwrap();
    for early in [&seen, &refresh] {
        assert!(
            channel
                .received_frame(session.send(early).unwrap())
                .is_empty()
        );
    }
    received(&mut session, &channel.set_screen(LIVE));
    assert_eq!(
        channel.received_frame(session.send(&seen).unwrap()),
        vec![Step::ScreenSeen { frame_id: 4 }]
    );
    assert_eq!(
        channel.received_frame(session.send(&refresh).unwrap()),
        vec![Step::RefreshScreen]
    );
}

fn welcome_clipboard(session: &mut tether_core::Session, channel: &PhoneChannel) -> Vec<Message> {
    let welcome = Message::welcome(vec![CLIPBOARD.into()]).unwrap();
    let steps = channel.received_frame(session.send(&welcome).unwrap());
    received(session, &steps)
}

fn clipboard_states(messages: &[Message]) -> Vec<(bool, bool)> {
    messages
        .iter()
        .filter_map(|message| match message {
            Message::ClipboardState { send, receive, .. } => Some((*send, *receive)),
            _ => None,
        })
        .collect()
}

fn copied_texts(messages: &[Message]) -> Vec<String> {
    messages
        .iter()
        .filter_map(|message| match message {
            Message::ClipboardText { data, .. } => Message::clipboard_text_of(data),
            _ => None,
        })
        .collect()
}

fn pc_clipboard(
    session: &mut tether_core::Session,
    channel: &PhoneChannel,
    send: bool,
    receive: bool,
) {
    let state = Message::clipboard_state(ClipboardState { send, receive }).unwrap();
    let steps = channel.received_frame(session.send(&state).unwrap());
    assert!(steps.is_empty(), "{steps:?}");
}

const BOTH_WAYS: ClipboardState = ClipboardState {
    send: true,
    receive: true,
};

#[test]
fn the_phone_says_how_it_shares_the_clipboard_once_asked() {
    let (desktop, code, channel) = setup();
    assert!(channel.set_clipboard(BOTH_WAYS).is_empty());
    let mut session = secured(&desktop, &code, &channel);
    let only_taking = ClipboardState {
        send: false,
        receive: true,
    };
    assert!(channel.set_clipboard(only_taking).is_empty());
    assert_eq!(
        clipboard_states(&welcome_clipboard(&mut session, &channel)),
        [(false, true)]
    );
    assert!(welcome_clipboard(&mut session, &channel).is_empty());
    assert!(channel.set_clipboard(only_taking).is_empty());
    let steps = channel.set_clipboard(ClipboardState::default());
    assert_eq!(
        clipboard_states(&received(&mut session, &steps)),
        [(false, false)]
    );
}

#[test]
fn copied_text_leaves_only_while_both_sides_allow_it() {
    let (desktop, code, channel) = setup();
    channel.set_clipboard(BOTH_WAYS);
    assert!(channel.share_clipboard("offline".into()).is_empty());
    let mut session = secured(&desktop, &code, &channel);
    assert!(channel.share_clipboard("before asking".into()).is_empty());
    welcome_clipboard(&mut session, &channel);
    assert!(channel.share_clipboard("before the PC".into()).is_empty());
    pc_clipboard(&mut session, &channel, true, false);
    assert!(
        channel
            .share_clipboard("PC does not take".into())
            .is_empty()
    );
    pc_clipboard(&mut session, &channel, false, true);
    let steps = channel.share_clipboard("one\ntwo".into());
    assert_eq!(
        copied_texts(&received(&mut session, &steps)),
        ["one\ntwo".to_string()]
    );
    assert_eq!(channel.unacknowledged(), 0);

    for text in [
        String::new(),
        "a\0b".into(),
        "x".repeat(MAX_CLIPBOARD_TEXT + 1),
    ] {
        assert!(channel.share_clipboard(text).is_empty());
    }
    let whole = channel.share_clipboard("x".repeat(MAX_CLIPBOARD_TEXT));
    assert_eq!(copied_texts(&received(&mut session, &whole)).len(), 1);

    let off = channel.set_clipboard(ClipboardState {
        send: false,
        receive: true,
    });
    received(&mut session, &off);
    assert!(channel.share_clipboard("switched off".into()).is_empty());
}

#[test]
fn text_from_a_pc_changes_the_clipboard_only_while_the_phone_takes_it() {
    let (desktop, code, channel) = setup();
    let mut session = secured(&desktop, &code, &channel);
    welcome_clipboard(&mut session, &channel);
    let text = Message::clipboard_text("from the PC").unwrap();
    assert!(
        channel
            .received_frame(session.send(&text).unwrap())
            .is_empty()
    );
    let on = channel.set_clipboard(ClipboardState {
        send: false,
        receive: true,
    });
    received(&mut session, &on);
    assert_eq!(
        channel.received_frame(session.send(&text).unwrap()),
        vec![Step::SetClipboard {
            text: "from the PC".into()
        }]
    );
    let off = channel.set_clipboard(ClipboardState {
        send: true,
        receive: false,
    });
    received(&mut session, &off);
    assert!(
        channel
            .received_frame(session.send(&text).unwrap())
            .is_empty()
    );
}

#[test]
fn clipboard_needs_negotiation_on_each_connection() {
    let (desktop, code, channel) = setup();
    channel.set_clipboard(BOTH_WAYS);
    let text = Message::clipboard_text("hello").unwrap();
    let state = Message::clipboard_state(BOTH_WAYS).unwrap();
    for message in [&text, &state] {
        let mut session = secured(&desktop, &code, &channel);
        assert_eq!(
            channel.received_frame(session.send(message).unwrap()),
            vec![Step::Reconnect]
        );
    }
    let mut session = secured(&desktop, &code, &channel);
    welcome_clipboard(&mut session, &channel);
    pc_clipboard(&mut session, &channel, true, true);
    assert_eq!(channel.share_clipboard("first".into()).len(), 1);

    let mut next = secured(&desktop, &code, &channel);
    assert!(channel.share_clipboard("second".into()).is_empty());
    welcome_clipboard(&mut next, &channel);
    assert!(channel.share_clipboard("third".into()).is_empty());
}
