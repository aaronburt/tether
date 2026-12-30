mod support;

use serde_json::{Value, json};
use support::*;
use tether_core::{ChannelId, Refusal, RelayEvent, Role, SetupKey};
use tether_relay::{Admin, Limits, Relay};
use tokio::net::TcpListener;

async fn relay(data: &Scratch, admin: Option<Admin>) -> (String, Relay) {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap().to_string();
    let relay = Relay::open(data.path(), Limits::default()).unwrap();
    let router = relay.router(admin);
    tokio::spawn(async move { axum::serve(listener, router).await.unwrap() });
    (address, relay)
}

fn admin_at(public_url: Option<&str>) -> Option<Admin> {
    Some(Admin {
        password: PASSWORD.into(),
        public_url: public_url.map(str::to_owned),
    })
}

fn admin() -> Option<Admin> {
    admin_at(Some("wss://relay.example.com"))
}

async fn post(address: &str, path: &str, body: Value) -> (u16, String) {
    http(address, "POST", path, &body).await
}

#[tokio::test]
async fn there_is_no_admin_page_until_a_password_is_set() {
    let data = Scratch::new();
    let (address, hub) = relay(&data, None).await;
    for (method, path) in [
        ("GET", "/admin"),
        ("POST", "/admin/api/list"),
        ("POST", "/admin/api/add"),
    ] {
        let body = json!({ "password": PASSWORD, "label": "x" });
        let (status, _) = http(&address, method, path, &body).await;
        assert_eq!(status, 404, "{path}");
    }
    assert!(hub.channels().is_empty());
}

#[tokio::test]
async fn a_wrong_password_reveals_and_changes_nothing() {
    let data = Scratch::new();
    let (address, hub) = relay(&data, admin()).await;
    let url = format!("ws://{address}/");
    let (channel, token) = register(&url, &hub).await;

    for password in ["", "correct horse battery stapl", &text(&token)] {
        for (path, body) in [
            ("/admin/api/list", json!({ "password": password })),
            (
                "/admin/api/add",
                json!({ "password": password, "label": "x" }),
            ),
            (
                "/admin/api/rename",
                json!({ "password": password, "channel": channel, "label": "x" }),
            ),
            (
                "/admin/api/remove",
                json!({ "password": password, "channel": channel }),
            ),
        ] {
            let (status, response) = post(&address, path, body).await;
            assert_eq!(status, 401, "{path}");
            assert!(!response.contains("tether-key"));
        }
    }
    assert_eq!(hub.channels().len(), 1);
    assert_eq!(hub.channels()[0].label, "");
    join(&url, Role::Desktop, channel, &token).await;
}

#[tokio::test]
async fn the_admin_adds_a_device_whose_setup_key_works_once() {
    let data = Scratch::new();
    let (address, hub) = relay(&data, admin_at(Some("ws://relay.local:8080"))).await;
    let url = format!("ws://{address}/");

    let added = json!({ "password": PASSWORD, "label": " Kitchen PC " });
    let (status, response) = post(&address, "/admin/api/add", added).await;
    assert_eq!(status, 200);
    assert!(response.contains("no-store"));
    let key = SetupKey::parse(json_body(&response)["code"].as_str().unwrap()).unwrap();
    assert_eq!(key.relay, "ws://relay.local:8080");

    let listed = hub.channels();
    assert_eq!(
        (listed[0].label.as_str(), listed[0].pending),
        ("Kitchen PC", true)
    );
    let mut early = Client::open(&url).await;
    early
        .request(&join_request(Role::Desktop, key.channel, &key.token))
        .await;
    early.refused(Refusal::Refused).await;

    let token = claim(&url, key.channel, &key.token).await;
    assert_ne!(token, key.token);
    assert!(!hub.channels()[0].pending);
    assert_eq!(
        answer(&url, &claim_request(key.channel, &key.token)).await,
        Received::Event(RelayEvent::Error {
            reason: Refusal::Refused
        })
    );
    join(&url, Role::Desktop, key.channel, &token).await;
}

#[tokio::test]
async fn no_device_is_added_without_a_usable_address_or_with_a_bad_name() {
    for public_url in [None, Some("https://relay.example.com")] {
        let data = Scratch::new();
        let (address, hub) = relay(&data, admin_at(public_url)).await;
        let body = json!({ "password": PASSWORD, "label": "x" });
        let (status, _) = post(&address, "/admin/api/add", body).await;
        assert_eq!(status, 409);
        assert!(hub.channels().is_empty());
    }
    let data = Scratch::new();
    let (address, hub) = relay(&data, admin()).await;
    for label in ["x".repeat(41), "a\nb".to_owned()] {
        let body = json!({ "password": PASSWORD, "label": label });
        let (status, _) = post(&address, "/admin/api/add", body).await;
        assert_eq!(status, 400);
    }
    assert!(hub.channels().is_empty());
}

#[tokio::test]
async fn the_admin_can_name_and_remove_devices() {
    let data = Scratch::new();
    let (address, hub) = relay(&data, admin()).await;
    let url = format!("ws://{address}/");
    let (channel, token) = register(&url, &hub).await;
    let (mut desktop, _) = join(&url, Role::Desktop, channel, &token).await;

    let (status, page) = http(&address, "GET", "/admin", &json!({})).await;
    assert_eq!(status, 200);
    assert!(page.contains("content-security-policy") && !page.contains("tether-key:1:"));

    let body = json!({ "password": PASSWORD, "channel": channel, "label": "Study PC" });
    let (status, _) = http(&address, "POST", "/admin/api/rename", &body).await;
    assert_eq!(status, 204);
    let long = json!({ "password": PASSWORD, "channel": channel, "label": "x".repeat(41) });
    let (status, _) = http(&address, "POST", "/admin/api/rename", &long).await;
    assert_eq!(status, 400);
    let unknown = json!({
        "password": PASSWORD, "channel": ChannelId::generate().unwrap(), "label": "x"
    });
    let (status, _) = http(&address, "POST", "/admin/api/rename", &unknown).await;
    assert_eq!(status, 404);

    let sign_in = json!({ "password": PASSWORD });
    let (status, response) = http(&address, "POST", "/admin/api/list", &sign_in).await;
    assert_eq!(status, 200);
    assert!(response.contains("no-store"));
    let view = json_body(&response);
    assert_eq!(view["channels"][0]["label"], "Study PC");
    assert_eq!(view["channels"][0]["desktop"], true);
    assert!(!response.contains(&text(&token)));

    let remove = json!({ "password": PASSWORD, "channel": channel });
    let (status, _) = http(&address, "POST", "/admin/api/remove", &remove).await;
    assert_eq!(status, 204);
    desktop
        .expect(RelayEvent::Error {
            reason: Refusal::Refused,
        })
        .await;
    let mut again = Client::open(&url).await;
    again
        .request(&join_request(Role::Desktop, channel, &token))
        .await;
    again.refused(Refusal::Refused).await;
}
