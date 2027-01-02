use proptest::prelude::*;
use tether_core::{
    CallAction, CallEntry, CallKind, CallState, ChannelId, DndState, Error, IncomingCall,
    Initiator, KeyPair, MAX_FRAME, MAX_SCREEN_CHUNK, MAX_SOUND_PACKET, MAX_SOUND_PACKETS, Message,
    Notification, PhoneNetwork, PhoneStatus, PowerState, Responder, ScreenControl,
    ScreenFrameChunk, ScreenState, ScreenStatus, ScreenVideoChunk, Secret, Session, core_self_test,
};

struct Desktop {
    keys: KeyPair,
    psk: Secret,
    channel: ChannelId,
}

impl Desktop {
    fn new() -> Self {
        Self {
            keys: KeyPair::generate().unwrap(),
            psk: Secret::generate().unwrap(),
            channel: ChannelId::generate().unwrap(),
        }
    }
}

struct Link {
    phone: Session,
    desktop: Session,
    wire: Vec<Vec<u8>>,
}

fn connect(phone: &KeyPair, desktop: &Desktop) -> Link {
    let (initiator, first) =
        Initiator::start(phone, desktop.keys.public(), &desktop.psk, &desktop.channel).unwrap();
    let (pending, reply) =
        Responder::accept(&desktop.keys, &desktop.psk, &desktop.channel, None, &first).unwrap();
    let mut phone_session = initiator.finish(&reply).unwrap();
    let hello = phone_session
        .send(&Message::hello(vec!["notifications".into()]).unwrap())
        .unwrap();
    let (desktop_session, peer, _) = pending.confirm(&hello).unwrap();
    assert_eq!(peer, *phone.public());
    Link {
        phone: phone_session,
        desktop: desktop_session,
        wire: vec![first, reply, hello],
    }
}

fn note(text: &str) -> Message {
    Message::notification_posted(Notification {
        key: "0|com.example|1".into(),
        app: "Example".into(),
        title: "Title".into(),
        text: text.into(),
        time: 1_700_000_000_000,
    })
    .unwrap()
}

fn contains(haystack: &[u8], needle: &[u8]) -> bool {
    haystack.windows(needle.len()).any(|w| w == needle)
}

#[test]
fn correct_keys_exchange_messages_both_ways() {
    let mut link = connect(&KeyPair::generate().unwrap(), &Desktop::new());
    for text in ["", "hello", "emoji 🙂 and mixed ქართული 中文 العربية"] {
        let sent = note(text);
        let frame = link.phone.send(&sent).unwrap();
        assert_eq!(link.desktop.receive(&frame).unwrap(), sent);
        let ack = Message::ack(sent.id().clone()).unwrap();
        let frame = link.desktop.send(&ack).unwrap();
        assert_eq!(link.phone.receive(&frame).unwrap(), ack);
    }
}

#[test]
fn wrong_pre_shared_secret_fails() {
    let desktop = Desktop::new();
    let phone = KeyPair::generate().unwrap();
    let wrong = Secret::generate().unwrap();
    let (initiator, first) =
        Initiator::start(&phone, desktop.keys.public(), &wrong, &desktop.channel).unwrap();
    let (pending, reply) =
        Responder::accept(&desktop.keys, &desktop.psk, &desktop.channel, None, &first).unwrap();
    assert_eq!(initiator.finish(&reply).err(), Some(Error::Handshake));
    assert!(pending.confirm(&[0u8; 64]).is_err());
}

#[test]
fn wrong_desktop_key_fails() {
    let desktop = Desktop::new();
    let impostor = KeyPair::generate().unwrap();
    let (_, first) = Initiator::start(
        &KeyPair::generate().unwrap(),
        impostor.public(),
        &desktop.psk,
        &desktop.channel,
    )
    .unwrap();
    let result = Responder::accept(&desktop.keys, &desktop.psk, &desktop.channel, None, &first);
    assert_eq!(result.err(), Some(Error::Handshake));
}

#[test]
fn another_channel_fails() {
    let desktop = Desktop::new();
    let (_, first) = Initiator::start(
        &KeyPair::generate().unwrap(),
        desktop.keys.public(),
        &desktop.psk,
        &ChannelId::generate().unwrap(),
    )
    .unwrap();
    let result = Responder::accept(&desktop.keys, &desktop.psk, &desktop.channel, None, &first);
    assert_eq!(result.err(), Some(Error::Handshake));
}

#[test]
fn a_second_phone_with_a_copied_code_is_refused() {
    let desktop = Desktop::new();
    let first_phone = KeyPair::generate().unwrap();
    let second_phone = KeyPair::generate().unwrap();
    let (_, first) = Initiator::start(
        &second_phone,
        desktop.keys.public(),
        &desktop.psk,
        &desktop.channel,
    )
    .unwrap();
    let result = Responder::accept(
        &desktop.keys,
        &desktop.psk,
        &desktop.channel,
        Some(first_phone.public()),
        &first,
    );
    assert_eq!(result.err(), Some(Error::UnknownPeer));
}

#[test]
fn a_replayed_handshake_cannot_be_confirmed() {
    let desktop = Desktop::new();
    let phone = KeyPair::generate().unwrap();
    let link = connect(&phone, &desktop);
    let (pending, _) = Responder::accept(
        &desktop.keys,
        &desktop.psk,
        &desktop.channel,
        Some(phone.public()),
        &link.wire[0],
    )
    .unwrap();
    assert_eq!(pending.confirm(&link.wire[2]).err(), Some(Error::Decrypt));
}

#[test]
fn every_altered_or_truncated_frame_is_rejected() {
    let phone = KeyPair::generate().unwrap();
    let desktop = Desktop::new();
    let message = note("tamper with me");
    let length = connect(&phone, &desktop)
        .phone
        .send(&message)
        .unwrap()
        .len();

    for i in 0..length {
        let mut link = connect(&phone, &desktop);
        let mut frame = link.phone.send(&message).unwrap();
        frame[i] ^= 1;
        assert_eq!(
            link.desktop.receive(&frame),
            Err(Error::Decrypt),
            "byte {i}"
        );

        let mut link = connect(&phone, &desktop);
        let frame = link.phone.send(&message).unwrap();
        assert!(link.desktop.receive(&frame[..i]).is_err(), "length {i}");
    }
}

#[test]
fn a_bad_frame_closes_the_session() {
    let mut link = connect(&KeyPair::generate().unwrap(), &Desktop::new());
    let good = link.phone.send(&note("good")).unwrap();
    assert!(link.desktop.receive(b"garbage garbage garbage").is_err());
    assert!(!link.desktop.is_open());
    assert_eq!(link.desktop.receive(&good), Err(Error::SessionClosed));
}

#[test]
fn replayed_and_reordered_frames_are_rejected() {
    let phone = KeyPair::generate().unwrap();
    let desktop = Desktop::new();

    let mut link = connect(&phone, &desktop);
    let frame = link.phone.send(&note("once")).unwrap();
    link.desktop.receive(&frame).unwrap();
    assert_eq!(link.desktop.receive(&frame), Err(Error::Decrypt));

    let mut link = connect(&phone, &desktop);
    let _first = link.phone.send(&note("first")).unwrap();
    let second = link.phone.send(&note("second")).unwrap();
    assert_eq!(link.desktop.receive(&second), Err(Error::Decrypt));
}

#[test]
fn reflected_frames_are_rejected() {
    let mut link = connect(&KeyPair::generate().unwrap(), &Desktop::new());
    let frame = link.phone.send(&note("boomerang")).unwrap();
    assert_eq!(link.phone.receive(&frame), Err(Error::Decrypt));
}

fn call(key: &str) -> Message {
    Message::call_logged(CallEntry {
        key: key.into(),
        number: "555-0199".into(),
        name: "Example Caller".into(),
        kind: CallKind::Missed,
        time: 1_700_000_000_000,
        duration: 0,
    })
    .unwrap()
}

#[test]
fn phone_status_is_private_and_only_flows_from_phone_to_desktop() {
    let mut link = connect(&KeyPair::generate().unwrap(), &Desktop::new());
    let message = Message::phone_status(PhoneStatus {
        name: "Example phone".into(),
        battery: Some(64),
        power: PowerState::Charging,
        network: PhoneNetwork::Wifi,
    })
    .unwrap();
    assert_eq!(link.desktop.send(&message), Err(Error::InvalidMessage));
    let frame = link.phone.send(&message).unwrap();
    assert!(!contains(&frame, b"Example phone"));
    assert!(!contains(&frame, b"phone.status"));
    assert_eq!(link.desktop.receive(&frame).unwrap(), message);
}

#[test]
fn each_side_may_only_send_its_own_message_types() {
    let mut link = connect(&KeyPair::generate().unwrap(), &Desktop::new());
    assert_eq!(link.desktop.send(&note("x")), Err(Error::InvalidMessage));
    assert_eq!(link.desktop.send(&call("1")), Err(Error::InvalidMessage));
    let media = Message::media_state(None).unwrap();
    assert_eq!(link.desktop.send(&media), Err(Error::InvalidMessage));
    for message in [
        Message::media_progress(None).unwrap(),
        Message::media_cover(1, None).unwrap(),
    ] {
        assert_eq!(link.desktop.send(&message), Err(Error::InvalidMessage));
    }
    let seek = Message::media_seek(1, 0).unwrap();
    assert_eq!(link.phone.send(&seek), Err(Error::InvalidMessage));
    let control = Message::media_control(1, tether_core::MediaAction::Play).unwrap();
    assert_eq!(link.phone.send(&control), Err(Error::InvalidMessage));
    let colors = Message::phone_colors(vec![1]).unwrap();
    assert_eq!(link.desktop.send(&colors), Err(Error::InvalidMessage));
    let ack = Message::ack(note("x").id().clone()).unwrap();
    assert_eq!(link.phone.send(&ack), Err(Error::InvalidMessage));
    let dismiss = Message::dismiss(vec![tether_core::NotificationRef {
        key: "k".into(),
        time: 1,
    }])
    .unwrap();
    assert_eq!(link.phone.send(&dismiss), Err(Error::InvalidMessage));
    let pull = Message::notifications_pull().unwrap();
    assert_eq!(link.phone.send(&pull), Err(Error::InvalidMessage));
    let complete = Message::notifications_complete(pull.id().clone(), true).unwrap();
    assert_eq!(link.desktop.send(&complete), Err(Error::InvalidMessage));
    let dnd_set = Message::dnd_set(true).unwrap();
    assert_eq!(link.phone.send(&dnd_set), Err(Error::InvalidMessage));
    let dnd_state = Message::dnd_state(DndState::default()).unwrap();
    assert_eq!(link.desktop.send(&dnd_state), Err(Error::InvalidMessage));
    let decline = Message::call_control(1, CallAction::Decline).unwrap();
    assert_eq!(link.phone.send(&decline), Err(Error::InvalidMessage));
    let call_state = Message::call_state(CallState::default()).unwrap();
    assert_eq!(link.desktop.send(&call_state), Err(Error::InvalidMessage));
    let screen_start = Message::screen_start().unwrap();
    assert_eq!(link.phone.send(&screen_start), Err(Error::InvalidMessage));
    let screen_stop = Message::screen_stop().unwrap();
    assert_eq!(link.phone.send(&screen_stop), Err(Error::InvalidMessage));
    let screen_control = Message::screen_control(ScreenControl::Back).unwrap();
    assert_eq!(link.phone.send(&screen_control), Err(Error::InvalidMessage));
    let screen_state = Message::screen_state(ScreenState::default()).unwrap();
    assert_eq!(link.desktop.send(&screen_state), Err(Error::InvalidMessage));
    let screen_frame = Message::screen_frame(ScreenFrameChunk {
        frame_id: 1,
        chunk: 0,
        total: 1,
        width: 320,
        height: 640,
        data: b"\xff\xd8\xff\xe0".to_vec(),
    })
    .unwrap();
    assert_eq!(link.desktop.send(&screen_frame), Err(Error::InvalidMessage));
    let screen_video = Message::screen_video(video_part(0, 1, b"\0\0\0\x01\x65".to_vec())).unwrap();
    assert_eq!(link.desktop.send(&screen_video), Err(Error::InvalidMessage));
    for feedback in [
        Message::screen_seen(1).unwrap(),
        Message::screen_refresh().unwrap(),
    ] {
        assert_eq!(link.phone.send(&feedback), Err(Error::InvalidMessage));
    }
}

#[test]
fn sound_is_sealed_strictly_bounded_and_only_comes_from_the_phone() {
    let phone = KeyPair::generate().unwrap();
    let desktop = Desktop::new();
    let largest = vec![0x41u8; MAX_SOUND_PACKET];
    let sound = [
        Message::sound_state(true).unwrap(),
        Message::sound_playing(true).unwrap(),
        Message::sound_packets(&vec![largest.clone(); MAX_SOUND_PACKETS]).unwrap(),
    ];
    for message in &sound {
        let mut link = connect(&phone, &desktop);
        assert_eq!(link.desktop.send(message), Err(Error::InvalidMessage));
        let sealed = link.phone.send(message).unwrap();
        for phrase in ["sound.", "allowed", "playing", "packets", "QUFBQUFB"] {
            assert!(!contains(&sealed, phrase.as_bytes()), "{phrase}");
        }
        assert_eq!(&link.desktop.receive(&sealed).unwrap(), message);
        assert_eq!(link.desktop.receive(&sealed), Err(Error::Decrypt));

        let mut link = connect(&phone, &desktop);
        let mut altered = link.phone.send(message).unwrap();
        altered[0] ^= 1;
        assert_eq!(link.desktop.receive(&altered), Err(Error::Decrypt));
    }

    for refused in [
        Vec::new(),
        vec![Vec::new()],
        vec![vec![1], Vec::new()],
        vec![vec![0; MAX_SOUND_PACKET + 1]],
        vec![vec![1]; MAX_SOUND_PACKETS + 1],
    ] {
        assert_eq!(Message::sound_packets(&refused), Err(Error::InvalidMessage));
    }
}

fn video_part(chunk: u16, total: u16, data: Vec<u8>) -> ScreenVideoChunk {
    ScreenVideoChunk {
        frame_id: 7,
        chunk,
        total,
        width: 720,
        height: 1600,
        key: true,
        data,
    }
}

#[test]
fn screen_video_is_sealed_and_strictly_bounded() {
    let phone = KeyPair::generate().unwrap();
    let desktop = Desktop::new();
    let video = Message::screen_video(video_part(0, 1, b"\0\0\0\x01\x65abc".to_vec())).unwrap();

    let mut link = connect(&phone, &desktop);
    let mut altered = link.phone.send(&video).unwrap();
    altered[0] ^= 1;
    assert_eq!(link.desktop.receive(&altered), Err(Error::Decrypt));

    let mut link = connect(&phone, &desktop);
    let sealed = link.phone.send(&video).unwrap();
    for phrase in ["screen.video", "frame_id", "AAAAAWVhYmM="] {
        assert!(!contains(&sealed, phrase.as_bytes()), "{phrase}");
    }
    assert_eq!(link.desktop.receive(&sealed).unwrap(), video);
    assert_eq!(link.desktop.receive(&sealed), Err(Error::Decrypt));

    for feedback in [
        Message::screen_seen(u32::MAX).unwrap(),
        Message::screen_refresh().unwrap(),
    ] {
        let mut link = connect(&phone, &desktop);
        let sealed = link.desktop.send(&feedback).unwrap();
        assert!(!contains(&sealed, b"screen."));
        assert_eq!(link.phone.receive(&sealed).unwrap(), feedback);
        assert_eq!(link.phone.receive(&sealed), Err(Error::Decrypt));
    }

    let mut full = vec![0x41u8; MAX_SCREEN_CHUNK];
    full[..4].copy_from_slice(b"\0\0\0\x01");
    assert!(Message::screen_video(video_part(0, 8, full.clone())).is_ok());
    assert!(Message::screen_video(video_part(0, 1, b"\0\0\x01\x65".to_vec())).is_ok());
    assert!(Message::screen_video(video_part(1, 2, b"tail".to_vec())).is_ok());
    full.push(0);
    let start = b"\0\0\0\x01".to_vec();
    for refused in [
        video_part(0, 1, full),
        video_part(0, 1, Vec::new()),
        video_part(0, 1, b"\xff\xd8\xff\xe0".to_vec()),
        video_part(0, 0, start.clone()),
        video_part(0, 9, start.clone()),
        video_part(2, 2, start.clone()),
        ScreenVideoChunk {
            width: 1,
            ..video_part(0, 1, start.clone())
        },
        ScreenVideoChunk {
            height: 4097,
            ..video_part(0, 1, start)
        },
    ] {
        assert_eq!(Message::screen_video(refused), Err(Error::InvalidMessage));
    }
}

#[test]
fn screen_tampering_replay_and_plaintext_absence_are_enforced() {
    let phone = KeyPair::generate().unwrap();
    let desktop = Desktop::new();
    let start = Message::screen_start().unwrap();
    let state = Message::screen_state(ScreenState {
        allowed: true,
        status: ScreenStatus::Live,
        can_control: true,
        width: 360,
        height: 720,
    })
    .unwrap();
    let frame_msg = Message::screen_frame(ScreenFrameChunk {
        frame_id: 7,
        chunk: 0,
        total: 1,
        width: 360,
        height: 720,
        data: vec![0xff, 0xd8, 0xff, 0xe0, 0x42, 0x43],
    })
    .unwrap();
    let control = Message::screen_control(ScreenControl::Tap { x: 0.25, y: 0.75 }).unwrap();

    let mut link = connect(&phone, &desktop);
    let mut altered = link.phone.send(&frame_msg).unwrap();
    altered[0] ^= 1;
    assert_eq!(link.desktop.receive(&altered), Err(Error::Decrypt));

    let mut link = connect(&phone, &desktop);
    let start_frame = link.desktop.send(&start).unwrap();
    assert!(!contains(&start_frame, b"screen.start"));
    assert_eq!(link.phone.receive(&start_frame).unwrap(), start);
    assert_eq!(link.phone.receive(&start_frame), Err(Error::Decrypt));

    let mut link = connect(&phone, &desktop);
    let state_frame = link.phone.send(&state).unwrap();
    for phrase in ["screen.state", "can_control", "live"] {
        assert!(!contains(&state_frame, phrase.as_bytes()), "{phrase}");
    }
    assert_eq!(link.desktop.receive(&state_frame).unwrap(), state);
    assert_eq!(link.desktop.receive(&state_frame), Err(Error::Decrypt));

    let mut link = connect(&phone, &desktop);
    let chunk_frame = link.phone.send(&frame_msg).unwrap();
    for phrase in ["screen.frame", "frame_id"] {
        assert!(!contains(&chunk_frame, phrase.as_bytes()), "{phrase}");
    }
    assert_eq!(link.desktop.receive(&chunk_frame).unwrap(), frame_msg);
    assert_eq!(link.desktop.receive(&chunk_frame), Err(Error::Decrypt));

    let mut link = connect(&phone, &desktop);
    let control_frame = link.desktop.send(&control).unwrap();
    for phrase in ["screen.control", "0.25", "tap"] {
        assert!(!contains(&control_frame, phrase.as_bytes()), "{phrase}");
    }
    assert_eq!(link.phone.receive(&control_frame).unwrap(), control);
    assert_eq!(link.phone.receive(&control_frame), Err(Error::Decrypt));

    let mut bad_chunk = vec![0u8; MAX_SCREEN_CHUNK + 1];
    bad_chunk[0] = 0xff;
    bad_chunk[1] = 0xd8;
    assert_eq!(
        Message::screen_frame(ScreenFrameChunk {
            frame_id: 1,
            chunk: 0,
            total: 1,
            width: 320,
            height: 640,
            data: bad_chunk,
        }),
        Err(Error::InvalidMessage)
    );
}

#[test]
fn dnd_tampering_replay_and_plaintext_absence_are_enforced() {
    let phone = KeyPair::generate().unwrap();
    let desktop = Desktop::new();
    let set = Message::dnd_set(true).unwrap();
    let state = Message::dnd_state(DndState {
        available: true,
        on: true,
        can_turn_off: false,
    })
    .unwrap();

    let mut link = connect(&phone, &desktop);
    let mut altered = link.desktop.send(&set).unwrap();
    altered[0] ^= 1;
    assert_eq!(link.phone.receive(&altered), Err(Error::Decrypt));

    let mut link = connect(&phone, &desktop);
    let set_frame = link.desktop.send(&set).unwrap();
    for phrase in ["dnd.set", "true"] {
        assert!(!contains(&set_frame, phrase.as_bytes()), "{phrase}");
    }
    assert_eq!(link.phone.receive(&set_frame).unwrap(), set);
    assert_eq!(link.phone.receive(&set_frame), Err(Error::Decrypt));

    let mut link = connect(&phone, &desktop);
    let state_frame = link.phone.send(&state).unwrap();
    for phrase in ["dnd.state", "available", "can_turn_off"] {
        assert!(!contains(&state_frame, phrase.as_bytes()), "{phrase}");
    }
    assert_eq!(link.desktop.receive(&state_frame).unwrap(), state);
    assert_eq!(link.desktop.receive(&state_frame), Err(Error::Decrypt));
}

#[test]
fn call_control_tampering_replay_and_plaintext_absence_are_enforced() {
    let phone = KeyPair::generate().unwrap();
    let desktop = Desktop::new();
    let decline = Message::call_control(1, CallAction::Decline).unwrap();
    let state = Message::call_state(CallState {
        available: true,
        incoming: Some(IncomingCall {
            call: 1,
            number: "555-0142".into(),
            name: "Secret Caller".into(),
            can_decline: true,
            can_silence: true,
            silenced: false,
        }),
    })
    .unwrap();

    let mut link = connect(&phone, &desktop);
    let mut altered = link.desktop.send(&decline).unwrap();
    altered[0] ^= 1;
    assert_eq!(link.phone.receive(&altered), Err(Error::Decrypt));

    let mut link = connect(&phone, &desktop);
    let frame = link.desktop.send(&decline).unwrap();
    for phrase in ["call.control", "decline"] {
        assert!(!contains(&frame, phrase.as_bytes()), "{phrase}");
    }
    assert_eq!(link.phone.receive(&frame).unwrap(), decline);
    assert_eq!(link.phone.receive(&frame), Err(Error::Decrypt));

    let mut link = connect(&phone, &desktop);
    let frame = link.phone.send(&state).unwrap();
    for phrase in ["call.state", "555-0142", "Secret Caller", "can_decline"] {
        assert!(!contains(&frame, phrase.as_bytes()), "{phrase}");
    }
    assert_eq!(link.desktop.receive(&frame).unwrap(), state);
    assert_eq!(link.desktop.receive(&frame), Err(Error::Decrypt));
}

#[test]
fn call_logged_tampering_replay_and_oversized_key_are_rejected() {
    let phone = KeyPair::generate().unwrap();
    let desktop = Desktop::new();
    let message = call("1");

    let mut link = connect(&phone, &desktop);
    let mut altered = link.phone.send(&message).unwrap();
    altered[0] ^= 1;
    assert_eq!(link.desktop.receive(&altered), Err(Error::Decrypt));

    let mut link = connect(&phone, &desktop);
    let frame = link.phone.send(&message).unwrap();
    assert_eq!(link.desktop.receive(&frame).unwrap(), message);
    assert_eq!(link.desktop.receive(&frame), Err(Error::Decrypt));

    let mut link = connect(&phone, &desktop);
    assert_eq!(
        link.phone.send(&call(&"k".repeat(513))),
        Err(Error::InvalidMessage)
    );
}

#[test]
fn a_new_connection_has_new_keys() {
    let phone = KeyPair::generate().unwrap();
    let desktop = Desktop::new();
    let mut old = connect(&phone, &desktop);
    let mut new = connect(&phone, &desktop);
    let message = note("same message");

    assert_ne!(old.wire[0], new.wire[0]);
    let old_frame = old.phone.send(&message).unwrap();
    let new_frame = new.phone.send(&message).unwrap();
    assert_ne!(old_frame, new_frame);
    assert_eq!(new.desktop.receive(&old_frame), Err(Error::Decrypt));
}

#[test]
fn identical_messages_produce_different_ciphertext() {
    let mut link = connect(&KeyPair::generate().unwrap(), &Desktop::new());
    let message = note("again");
    assert_ne!(
        link.phone.send(&message).unwrap(),
        link.phone.send(&message).unwrap()
    );
}

#[test]
fn four_parties_each_see_only_what_they_should() {
    const FOR_A: &str = "test-phrase-for-desktop-a";
    const FOR_B: &str = "test-phrase-for-desktop-b";
    let (a, b) = (Desktop::new(), Desktop::new());
    let (phone_a, phone_b) = (KeyPair::generate().unwrap(), KeyPair::generate().unwrap());
    let mut link_a = connect(&phone_a, &a);
    let mut link_b = connect(&phone_b, &b);

    let frame_a = link_a.phone.send(&note(FOR_A)).unwrap();
    let frame_b = link_b.phone.send(&note(FOR_B)).unwrap();

    let expect = |message: Message, phrase: &str| {
        assert!(matches!(message, Message::NotificationPosted { text, .. } if text == phrase));
    };
    expect(link_a.desktop.receive(&frame_a).unwrap(), FOR_A);
    expect(link_b.desktop.receive(&frame_b).unwrap(), FOR_B);

    let mut other_a = connect(&phone_a, &a);
    let mut other_b = connect(&phone_b, &b);
    assert_eq!(other_a.desktop.receive(&frame_b), Err(Error::Decrypt));
    assert_eq!(other_b.desktop.receive(&frame_a), Err(Error::Decrypt));

    let recorded: Vec<&Vec<u8>> = link_a
        .wire
        .iter()
        .chain(&link_b.wire)
        .chain([&frame_a, &frame_b])
        .collect();
    for frame in &recorded {
        for phrase in [FOR_A, FOR_B, "Example", "notification.posted", "hello"] {
            assert!(!contains(frame, phrase.as_bytes()), "{phrase} in the clear");
        }
    }
    let listener = Desktop::new();
    for first in [&link_a.wire[0], &link_b.wire[0]] {
        let result = Responder::accept(
            &listener.keys,
            &listener.psk,
            &listener.channel,
            None,
            first,
        );
        assert_eq!(result.err(), Some(Error::Handshake));
    }
    for frame in [&frame_a, &frame_b] {
        let mut own = connect(&KeyPair::generate().unwrap(), &listener);
        assert_eq!(own.desktop.receive(frame), Err(Error::Decrypt));
    }
}

#[test]
fn hundreds_of_messages_in_a_row() {
    let mut link = connect(&KeyPair::generate().unwrap(), &Desktop::new());
    for i in 0..500 {
        let sent = note(&format!("message {i}"));
        let frame = link.phone.send(&sent).unwrap();
        assert_eq!(link.desktop.receive(&frame).unwrap(), sent);
    }
}

#[test]
fn oversized_input_is_rejected() {
    let desktop = Desktop::new();
    let huge = vec![0u8; MAX_FRAME + 1];
    let result = Responder::accept(&desktop.keys, &desktop.psk, &desktop.channel, None, &huge);
    assert_eq!(result.err(), Some(Error::Handshake));
    let mut link = connect(&KeyPair::generate().unwrap(), &desktop);
    assert_eq!(link.desktop.receive(&huge), Err(Error::TooLarge));
}

#[test]
fn self_test_passes() {
    assert!(core_self_test().unwrap().ends_with("OK"));
}

fn bytes() -> impl Strategy<Value = Vec<u8>> {
    proptest::collection::vec(any::<u8>(), 0..2048)
}

proptest! {
    #[test]
    fn random_handshake_messages_are_rejected(input in bytes()) {
        let desktop = Desktop::new();
        prop_assert!(
            Responder::accept(&desktop.keys, &desktop.psk, &desktop.channel, None, &input).is_err()
        );
        let (initiator, _) = Initiator::start(
            &KeyPair::generate().unwrap(),
            desktop.keys.public(),
            &desktop.psk,
            &desktop.channel,
        )
        .unwrap();
        prop_assert!(initiator.finish(&input).is_err());
    }

    #[test]
    fn random_frames_are_rejected(input in bytes()) {
        let mut link = connect(&KeyPair::generate().unwrap(), &Desktop::new());
        prop_assert!(link.desktop.receive(&input).is_err());
    }
}
