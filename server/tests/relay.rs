mod support;

use std::time::Duration;

use support::*;
use tether_core::{
    ChannelId, ChannelSummary, ClientRequest, MAX_FRAME, MAX_LABEL, PROTOCOL_VERSION, Refusal,
    RelayEvent, Role, Secret, SetupString,
};
use tether_relay::Limits;

struct Setup {
    url: String,
    key: Secret,
    data: Scratch,
}

async fn relay_with(limits: Limits) -> Setup {
    let data = Scratch::new();
    let key = Secret::generate().unwrap();
    let url = start(data.path(), &key, limits).await;
    Setup { url, key, data }
}

async fn relay() -> Setup {
    relay_with(Limits::default()).await
}

#[tokio::test]
async fn frames_are_forwarded_untouched_both_ways() {
    let relay = relay().await;
    let (channel, token) = register(&relay.url, &relay.key).await;
    let (mut desktop, present) = join(&relay.url, Role::Desktop, channel, &token).await;
    assert!(!present);
    let (mut phone, present) = join(&relay.url, Role::Phone, channel, &token).await;
    assert!(present);
    desktop.expect(RelayEvent::Peer { present: true }).await;

    let largest = vec![7u8; MAX_FRAME];
    for frame in [vec![], vec![0, 255, 1], largest] {
        phone.send(frame.clone()).await;
        assert_eq!(desktop.frame().await, frame);
        desktop.send(frame.clone()).await;
        assert_eq!(phone.frame().await, frame);
    }

    drop(phone);
    desktop.expect(RelayEvent::Peer { present: false }).await;
}

#[tokio::test]
async fn nothing_is_held_for_an_absent_peer() {
    let relay = relay().await;
    let (channel, token) = register(&relay.url, &relay.key).await;
    let (mut phone, _) = join(&relay.url, Role::Phone, channel, &token).await;
    phone.send(b"sent to nobody".to_vec()).await;
    tokio::time::sleep(Duration::from_millis(200)).await;

    let (mut desktop, _) = join(&relay.url, Role::Desktop, channel, &token).await;
    phone.expect(RelayEvent::Peer { present: true }).await;
    phone.send(b"sent live".to_vec()).await;
    assert_eq!(desktop.frame().await, b"sent live");
}

#[tokio::test]
async fn a_wrong_token_or_channel_is_refused() {
    let relay = relay().await;
    let (channel, token) = register(&relay.url, &relay.key).await;
    let (_, other_token) = register(&relay.url, &relay.key).await;

    for request in [
        join_request(Role::Phone, channel, &Secret::generate().unwrap()),
        join_request(Role::Phone, channel, &other_token),
        join_request(Role::Phone, ChannelId::generate().unwrap(), &token),
    ] {
        let mut client = Client::open(&relay.url).await;
        client.request(&request).await;
        client.refused(Refusal::Refused).await;
    }
}

#[tokio::test]
async fn only_the_relay_key_can_register_or_revoke() {
    let relay = relay().await;
    let (channel, _) = register(&relay.url, &relay.key).await;
    let wrong = Secret::generate().unwrap();

    for request in [
        ClientRequest::Register {
            version: PROTOCOL_VERSION,
            relay_key: wrong.clone(),
        },
        ClientRequest::Revoke {
            version: PROTOCOL_VERSION,
            relay_key: wrong,
            channel,
        },
    ] {
        let mut client = Client::open(&relay.url).await;
        client.request(&request).await;
        client.refused(Refusal::Refused).await;
    }
}

#[tokio::test]
async fn revoking_disconnects_both_sides_and_kills_the_token() {
    let relay = relay().await;
    let (channel, token) = register(&relay.url, &relay.key).await;
    let (mut desktop, _) = join(&relay.url, Role::Desktop, channel, &token).await;
    let (mut phone, _) = join(&relay.url, Role::Phone, channel, &token).await;
    desktop.expect(RelayEvent::Peer { present: true }).await;

    let mut admin = Client::open(&relay.url).await;
    admin
        .request(&ClientRequest::Revoke {
            version: PROTOCOL_VERSION,
            relay_key: relay.key.clone(),
            channel,
        })
        .await;
    admin.expect(RelayEvent::Revoked).await;

    desktop.refused(Refusal::Refused).await;
    phone.refused(Refusal::Refused).await;
    let mut again = Client::open(&relay.url).await;
    again
        .request(&join_request(Role::Phone, channel, &token))
        .await;
    again.refused(Refusal::Refused).await;
}

#[tokio::test]
async fn a_new_connection_replaces_the_old_one_in_the_same_role() {
    let relay = relay().await;
    let (channel, token) = register(&relay.url, &relay.key).await;
    let (mut desktop, _) = join(&relay.url, Role::Desktop, channel, &token).await;
    let (mut old, _) = join(&relay.url, Role::Phone, channel, &token).await;
    desktop.expect(RelayEvent::Peer { present: true }).await;

    let (mut new, present) = join(&relay.url, Role::Phone, channel, &token).await;
    assert!(present);
    old.refused(Refusal::Replaced).await;
    desktop.expect(RelayEvent::Peer { present: false }).await;
    desktop.expect(RelayEvent::Peer { present: true }).await;

    old.try_send(b"from the old one".to_vec()).await;
    new.send(b"from the new one".to_vec()).await;
    assert_eq!(desktop.frame().await, b"from the new one");
}

#[tokio::test]
async fn other_channels_never_see_a_frame() {
    let relay = relay().await;
    let (a, a_token) = register(&relay.url, &relay.key).await;
    let (b, b_token) = register(&relay.url, &relay.key).await;
    let (mut desktop_a, _) = join(&relay.url, Role::Desktop, a, &a_token).await;
    let (mut desktop_b, _) = join(&relay.url, Role::Desktop, b, &b_token).await;
    let (mut phone_a, _) = join(&relay.url, Role::Phone, a, &a_token).await;
    let (mut phone_b, _) = join(&relay.url, Role::Phone, b, &b_token).await;
    desktop_a.expect(RelayEvent::Peer { present: true }).await;
    desktop_b.expect(RelayEvent::Peer { present: true }).await;

    phone_a.send(b"for a".to_vec()).await;
    phone_b.send(b"for b".to_vec()).await;
    assert_eq!(desktop_a.frame().await, b"for a");
    assert_eq!(desktop_b.frame().await, b"for b");
}

#[tokio::test]
async fn bad_first_messages_are_refused() {
    let relay = relay().await;
    let old_version = serde_json::to_string(&ClientRequest::Register {
        version: PROTOCOL_VERSION + 1,
        relay_key: relay.key.clone(),
    })
    .unwrap();
    for (message, reason) in [
        (old_version, Refusal::Version),
        ("not json".to_owned(), Refusal::BadRequest),
        (r#"{"type":"dance"}"#.to_owned(), Refusal::BadRequest),
    ] {
        let mut client = Client::open(&relay.url).await;
        client.send_text(message).await;
        client.refused(reason).await;
    }
    let mut client = Client::open(&relay.url).await;
    client.send(vec![1, 2, 3]).await;
    client.refused(Refusal::BadRequest).await;
}

#[tokio::test]
async fn oversized_frames_end_the_connection() {
    let relay = relay().await;
    let (channel, token) = register(&relay.url, &relay.key).await;
    let (mut desktop, _) = join(&relay.url, Role::Desktop, channel, &token).await;
    let (mut phone, _) = join(&relay.url, Role::Phone, channel, &token).await;
    desktop.expect(RelayEvent::Peer { present: true }).await;

    phone.try_send(vec![0; MAX_FRAME + 1]).await;
    desktop.expect(RelayEvent::Peer { present: false }).await;
}

#[tokio::test]
async fn flooding_is_cut_off() {
    let relay = relay_with(Limits {
        frame_burst: 5.0,
        frames_per_second: 1.0,
        ..Limits::default()
    })
    .await;
    let (channel, token) = register(&relay.url, &relay.key).await;
    let (mut phone, _) = join(&relay.url, Role::Phone, channel, &token).await;
    for _ in 0..20 {
        phone.try_send(vec![0]).await;
    }
    phone.refused(Refusal::RateLimited).await;
}

#[tokio::test]
async fn connections_are_capped_and_idle_ones_dropped() {
    let relay = relay_with(Limits {
        connections: 1,
        hello_timeout: Duration::from_millis(300),
        ..Limits::default()
    })
    .await;
    let mut first = Client::open(&relay.url).await;
    let mut second = Client::open(&relay.url).await;
    second.refused(Refusal::Full).await;
    first.refused(Refusal::BadRequest).await;
}

#[tokio::test]
async fn a_silent_peer_is_dropped() {
    let relay = relay_with(Limits {
        idle_timeout: Duration::from_millis(500),
        ping_every: Duration::from_secs(60),
        ..Limits::default()
    })
    .await;
    let (channel, token) = register(&relay.url, &relay.key).await;
    let (mut phone, _) = join(&relay.url, Role::Phone, channel, &token).await;
    tokio::time::sleep(Duration::from_millis(900)).await;
    assert_eq!(phone.next().await, Received::Closed);
}

#[tokio::test]
async fn tokens_are_stored_only_as_hashes() {
    let relay = relay().await;
    let (_, token) = register(&relay.url, &relay.key).await;
    let stored = std::fs::read_to_string(relay.data.path().join("channels.json")).unwrap();
    assert!(!stored.contains(&text(&token)));
    assert!(!stored.contains(&text(&relay.key)));
}

#[tokio::test]
async fn the_program_survives_a_restart_and_logs_no_secrets() {
    let data = Scratch::new();
    let address = free_address();
    let url = format!("ws://{address}/");

    let running = Binary::start(data.path(), address).await;
    let printed = std::process::Command::new(env!("CARGO_BIN_EXE_tether-relay"))
        .arg("setup")
        .env("TETHER_DATA_DIR", data.path())
        .env("TETHER_PUBLIC_URL", &url)
        .env_remove("TETHER_RELAY_KEY")
        .output()
        .unwrap();
    assert!(printed.status.success());
    let setup = SetupString::parse(&String::from_utf8(printed.stdout).unwrap()).unwrap();
    assert_eq!(setup.relay, url);

    let (channel, token) = register(&url, &setup.relay_key).await;
    let (mut phone, _) = join(&url, Role::Phone, channel, &token).await;
    let (mut desktop, _) = join(&url, Role::Desktop, channel, &token).await;
    phone.expect(RelayEvent::Peer { present: true }).await;
    phone.send(b"do-not-log-this-frame".to_vec()).await;
    desktop.frame().await;
    let mut logs = running.stop();
    assert_eq!(phone.next().await, Received::Closed);

    let running = Binary::start(data.path(), address).await;
    let (mut phone, _) = join(&url, Role::Phone, channel, &token).await;
    let (mut desktop, present) = join(&url, Role::Desktop, channel, &token).await;
    assert!(present);
    phone.expect(RelayEvent::Peer { present: true }).await;
    desktop.send(b"after the restart".to_vec()).await;
    assert_eq!(phone.frame().await, b"after the restart");
    logs.push_str(&running.stop());

    assert!(logs.contains("joined"), "{logs}");
    for secret in [
        text(&setup.relay_key),
        text(&token),
        "do-not-log-this-frame".to_owned(),
    ] {
        assert!(!logs.contains(&secret), "{logs}");
    }
}

async fn answer(url: &str, request: ClientRequest) -> Received {
    let mut client = Client::open(url).await;
    client.request(&request).await;
    client.next().await
}

fn list_request(key: &Secret) -> ClientRequest {
    ClientRequest::List {
        version: PROTOCOL_VERSION,
        relay_key: key.clone(),
    }
}

fn label_request(key: &Secret, channel: ChannelId, label: &str) -> ClientRequest {
    ClientRequest::Label {
        version: PROTOCOL_VERSION,
        relay_key: key.clone(),
        channel,
        label: label.into(),
    }
}

async fn channels(url: &str, key: &Secret) -> Vec<ChannelSummary> {
    match answer(url, list_request(key)).await {
        Received::Event(RelayEvent::Channels { channels }) => channels,
        other => panic!("not listed: {other:?}"),
    }
}

#[tokio::test]
async fn the_relay_key_holder_can_list_and_name_channels() {
    let relay = relay().await;
    let (first, token) = register(&relay.url, &relay.key).await;
    let (second, _) = register(&relay.url, &relay.key).await;
    let (_desktop, _) = join(&relay.url, Role::Desktop, first, &token).await;

    let labelled = answer(&relay.url, label_request(&relay.key, first, "  Study PC ")).await;
    assert_eq!(labelled, Received::Event(RelayEvent::Labelled));

    let listed = channels(&relay.url, &relay.key).await;
    assert_eq!(listed.len(), 2);
    assert_eq!(
        (listed[0].channel, listed[0].label.as_str()),
        (first, "Study PC")
    );
    assert!(listed[0].desktop && !listed[0].phone && listed[0].added > 0);
    assert_eq!((listed[1].channel, listed[1].label.as_str()), (second, ""));
    assert!(!listed[1].desktop && !listed[1].phone);

    let restarted = start(relay.data.path(), &relay.key, Limits::default()).await;
    assert_eq!(channels(&restarted, &relay.key).await[0].label, "Study PC");
}

#[tokio::test]
async fn listing_and_naming_are_refused_without_the_key_or_with_bad_input() {
    let relay = relay().await;
    let (channel, token) = register(&relay.url, &relay.key).await;
    let stranger = Secret::generate().unwrap();

    for (request, reason) in [
        (list_request(&stranger), Refusal::Refused),
        (list_request(&token), Refusal::Refused),
        (label_request(&stranger, channel, "x"), Refusal::Refused),
        (
            label_request(&relay.key, ChannelId::generate().unwrap(), "x"),
            Refusal::Refused,
        ),
        (
            label_request(&relay.key, channel, &"x".repeat(MAX_LABEL + 1)),
            Refusal::BadRequest,
        ),
        (
            label_request(&relay.key, channel, "a\nb"),
            Refusal::BadRequest,
        ),
    ] {
        assert_eq!(
            answer(&relay.url, request).await,
            Received::Event(RelayEvent::Error { reason })
        );
    }
    assert_eq!(channels(&relay.url, &relay.key).await[0].label, "");
}
