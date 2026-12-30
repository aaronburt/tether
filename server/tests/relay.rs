mod support;

use std::time::Duration;

use serde_json::json;
use support::*;
use tether_core::{
    ChannelId, ClientRequest, MAX_FRAME, PROTOCOL_VERSION, Refusal, RelayEvent, Role, Secret,
    SetupKey,
};
use tether_relay::{Limits, MAX_LABEL, Relay};

struct Running {
    url: String,
    hub: Relay,
    data: Scratch,
}

async fn relay_with(limits: Limits) -> Running {
    let data = Scratch::new();
    let (url, hub) = start(data.path(), limits).await;
    Running { url, hub, data }
}

async fn relay() -> Running {
    relay_with(Limits::default()).await
}

fn refusal(reason: Refusal) -> Received {
    Received::Event(RelayEvent::Error { reason })
}

#[tokio::test]
async fn frames_are_forwarded_untouched_both_ways() {
    let relay = relay().await;
    let (channel, token) = register(&relay.url, &relay.hub).await;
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
    let (channel, token) = register(&relay.url, &relay.hub).await;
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
    let (channel, token) = register(&relay.url, &relay.hub).await;
    let (_, other_token) = register(&relay.url, &relay.hub).await;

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
async fn a_setup_key_is_claimed_only_once_and_cannot_join() {
    let relay = relay().await;
    let (channel, key) = relay.hub.add("").unwrap();
    assert_eq!(
        answer(&relay.url, &join_request(Role::Desktop, channel, &key)).await,
        refusal(Refusal::Refused)
    );
    for wrong in [
        claim_request(channel, &Secret::generate().unwrap()),
        claim_request(ChannelId::generate().unwrap(), &key),
    ] {
        assert_eq!(answer(&relay.url, &wrong).await, refusal(Refusal::Refused));
    }

    let token = claim(&relay.url, channel, &key).await;
    for used in [&key, &token] {
        assert_eq!(
            answer(&relay.url, &claim_request(channel, used)).await,
            refusal(Refusal::Refused)
        );
    }
    assert_eq!(
        answer(&relay.url, &join_request(Role::Desktop, channel, &key)).await,
        refusal(Refusal::Refused)
    );
    join(&relay.url, Role::Desktop, channel, &token).await;
}

#[tokio::test]
async fn a_device_can_leave_only_its_own_channel() {
    let relay = relay().await;
    let (channel, token) = register(&relay.url, &relay.hub).await;
    let (other, other_token) = register(&relay.url, &relay.hub).await;

    for wrong in [&other_token, &Secret::generate().unwrap()] {
        assert_eq!(
            answer(&relay.url, &leave_request(channel, wrong)).await,
            refusal(Refusal::Refused)
        );
    }
    assert_eq!(relay.hub.channels().len(), 2);

    for _ in 0..2 {
        assert_eq!(
            answer(&relay.url, &leave_request(channel, &token)).await,
            Received::Event(RelayEvent::Left)
        );
    }
    assert_eq!(relay.hub.channels()[0].channel, other);
    join(&relay.url, Role::Desktop, other, &other_token).await;
}

#[tokio::test]
async fn clients_can_no_longer_add_list_name_or_remove_devices() {
    let relay = relay().await;
    let (channel, token) = register(&relay.url, &relay.hub).await;
    let key = text(&token);
    let channel_text = serde_json::to_value(channel).unwrap();

    for request in [
        json!({ "type": "register", "version": 1, "relay_key": key }),
        json!({ "type": "revoke", "version": 1, "relay_key": key, "channel": channel_text }),
        json!({ "type": "list", "version": 1, "relay_key": key }),
        json!({ "type": "label", "version": 1, "relay_key": key, "channel": channel_text, "label": "x" }),
        json!({ "type": "add", "version": 1, "label": "x" }),
    ] {
        let mut client = Client::open(&relay.url).await;
        client.send_text(request.to_string()).await;
        client.refused(Refusal::BadRequest).await;
    }
    let listed = relay.hub.channels();
    assert_eq!((listed.len(), listed[0].label.as_str()), (1, ""));
}

#[tokio::test]
async fn removing_disconnects_both_sides_and_kills_the_token() {
    let relay = relay().await;
    let (channel, token) = register(&relay.url, &relay.hub).await;
    let (mut desktop, _) = join(&relay.url, Role::Desktop, channel, &token).await;
    let (mut phone, _) = join(&relay.url, Role::Phone, channel, &token).await;
    desktop.expect(RelayEvent::Peer { present: true }).await;

    relay.hub.remove(channel).unwrap();

    desktop.refused(Refusal::Refused).await;
    phone.refused(Refusal::Refused).await;
    assert_eq!(
        answer(&relay.url, &join_request(Role::Phone, channel, &token)).await,
        refusal(Refusal::Refused)
    );
}

#[tokio::test]
async fn a_new_connection_replaces_the_old_one_in_the_same_role() {
    let relay = relay().await;
    let (channel, token) = register(&relay.url, &relay.hub).await;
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
    let (a, a_token) = register(&relay.url, &relay.hub).await;
    let (b, b_token) = register(&relay.url, &relay.hub).await;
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
    let old_version = serde_json::to_string(&ClientRequest::Claim {
        version: PROTOCOL_VERSION + 1,
        channel: ChannelId::generate().unwrap(),
        token: Secret::generate().unwrap(),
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
    let (channel, token) = register(&relay.url, &relay.hub).await;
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
    let (channel, token) = register(&relay.url, &relay.hub).await;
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
    let (channel, token) = register(&relay.url, &relay.hub).await;
    let (mut phone, _) = join(&relay.url, Role::Phone, channel, &token).await;
    tokio::time::sleep(Duration::from_millis(900)).await;
    assert_eq!(phone.next().await, Received::Closed);
}

#[tokio::test]
async fn tokens_are_stored_only_as_hashes() {
    let relay = relay().await;
    let (channel, key) = relay.hub.add("").unwrap();
    let stored = || std::fs::read_to_string(relay.data.path().join("channels.json")).unwrap();
    assert!(!stored().contains(&text(&key)));
    let token = claim(&relay.url, channel, &key).await;
    assert!(!stored().contains(&text(&token)));
}

#[tokio::test]
async fn names_and_unused_keys_survive_a_restart() {
    let relay = relay().await;
    let (first, token) = register(&relay.url, &relay.hub).await;
    let (second, key) = relay.hub.add("Waiting").unwrap();
    relay.hub.rename(first, "  Study PC ").unwrap();
    for bad in ["x".repeat(MAX_LABEL + 1), "a\nb".to_owned()] {
        assert_eq!(relay.hub.rename(first, &bad), Err(Refusal::BadRequest));
    }
    assert_eq!(
        relay.hub.rename(ChannelId::generate().unwrap(), "x"),
        Err(Refusal::Refused)
    );

    let (url, restarted) = start(relay.data.path(), Limits::default()).await;
    let listed = restarted.channels();
    assert_eq!(
        (listed[0].label.as_str(), listed[0].pending),
        ("Study PC", false)
    );
    assert_eq!((listed[1].channel, listed[1].pending), (second, true));
    assert!(listed[0].added > 0);
    join(&url, Role::Desktop, first, &token).await;
    claim(&url, second, &key).await;
}

#[tokio::test]
async fn a_channel_saved_by_an_earlier_relay_still_connects() {
    let relay = relay().await;
    let (channel, token) = register(&relay.url, &relay.hub).await;
    std::fs::remove_file(relay.data.path().join("channel-details.json")).unwrap();

    let (url, restarted) = start(relay.data.path(), Limits::default()).await;
    assert!(!restarted.channels()[0].pending);
    join(&url, Role::Desktop, channel, &token).await;
}

#[tokio::test]
async fn the_program_survives_a_restart_and_logs_no_secrets() {
    let data = Scratch::new();
    let address = free_address();
    let url = format!("ws://{address}/");

    let running = Binary::start(data.path(), address).await;
    let body = json!({ "password": PASSWORD, "label": "Study PC" });
    let (status, response) = http(&address.to_string(), "POST", "/admin/api/add", &body).await;
    assert_eq!(status, 200);
    let key = SetupKey::parse(json_body(&response)["code"].as_str().unwrap()).unwrap();
    assert_eq!(key.relay, url);

    let channel = key.channel;
    let token = claim(&url, channel, &key.token).await;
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
        text(&key.token),
        text(&token),
        PASSWORD.to_owned(),
        "do-not-log-this-frame".to_owned(),
    ] {
        assert!(!logs.contains(&secret), "{logs}");
    }
}
