mod support;

use serde_json::{Value, json};
use support::*;
use tether_core::{ChannelId, Refusal, RelayEvent, Role, Secret, SetupString};
use tether_relay::{Admin, Limits, app_with_admin};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::{TcpListener, TcpStream},
};

const PASSWORD: &str = "correct horse battery staple";

async fn relay(data: &Scratch, key: &Secret, admin: Option<Admin>) -> String {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap().to_string();
    let router = app_with_admin(data.path(), key, Limits::default(), admin).unwrap();
    tokio::spawn(async move { axum::serve(listener, router).await.unwrap() });
    address
}

fn admin() -> Option<Admin> {
    Some(Admin {
        password: PASSWORD.into(),
        public_url: Some("wss://relay.example.com".into()),
    })
}

async fn http(address: &str, method: &str, path: &str, body: &Value) -> (u16, String) {
    let body = body.to_string();
    let request = format!(
        "{method} {path} HTTP/1.1\r\nhost: {address}\r\ncontent-type: application/json\r\n\
         content-length: {}\r\nconnection: close\r\n\r\n{body}",
        body.len()
    );
    let mut stream = TcpStream::connect(address).await.unwrap();
    stream.write_all(request.as_bytes()).await.unwrap();
    let mut response = String::new();
    stream.read_to_string(&mut response).await.unwrap();
    let status = response.split_whitespace().nth(1).unwrap().parse().unwrap();
    (status, response)
}

fn json_body(response: &str) -> Value {
    serde_json::from_str(response.split_once("\r\n\r\n").unwrap().1).unwrap()
}

#[tokio::test]
async fn there_is_no_admin_page_until_a_password_is_set() {
    let data = Scratch::new();
    let address = relay(&data, &Secret::generate().unwrap(), None).await;
    for (method, path) in [("GET", "/admin"), ("POST", "/admin/api/list")] {
        let (status, _) = http(&address, method, path, &json!({ "password": PASSWORD })).await;
        assert_eq!(status, 404, "{path}");
    }
}

#[tokio::test]
async fn a_wrong_password_reveals_and_changes_nothing() {
    let data = Scratch::new();
    let key = Secret::generate().unwrap();
    let address = relay(&data, &key, admin()).await;
    let url = format!("ws://{address}/");
    let (channel, token) = register(&url, &key).await;

    for password in ["", "correct horse battery stapl", &text(&key)] {
        for (path, body) in [
            ("/admin/api/list", json!({ "password": password })),
            (
                "/admin/api/rename",
                json!({ "password": password, "channel": channel, "label": "x" }),
            ),
            (
                "/admin/api/remove",
                json!({ "password": password, "channel": channel }),
            ),
        ] {
            let (status, response) = http(&address, "POST", path, &body).await;
            assert_eq!(status, 401, "{path}");
            assert!(!response.contains("tether-setup"));
        }
    }
    join(&url, Role::Desktop, channel, &token).await;
}

#[tokio::test]
async fn the_admin_can_see_the_setup_string_name_and_remove_devices() {
    let data = Scratch::new();
    let key = Secret::generate().unwrap();
    let address = relay(&data, &key, admin()).await;
    let url = format!("ws://{address}/");
    let (channel, token) = register(&url, &key).await;
    let (mut desktop, _) = join(&url, Role::Desktop, channel, &token).await;

    let (status, page) = http(&address, "GET", "/admin", &json!({})).await;
    assert_eq!(status, 200);
    assert!(page.contains("content-security-policy") && !page.contains("tether-setup:1:"));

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
    let setup = SetupString::parse(view["setup"].as_str().unwrap()).unwrap();
    assert_eq!(setup.relay_key, key);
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
