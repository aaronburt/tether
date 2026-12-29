mod support;

use std::{
    io::{BufRead, BufReader},
    net::{TcpListener, TcpStream},
    process::{Child, Command, Output, Stdio},
    time::{Duration, Instant},
};

use support::*;
use tether_core::{AgentCode, Refusal, Role};

const BINARY: &str = env!("CARGO_BIN_EXE_tether-relay");

struct Running(Child);

impl Drop for Running {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

fn command(data: &Scratch, port: u16, arguments: &[&str]) -> Command {
    let mut command = Command::new(BINARY);
    command
        .args(arguments)
        .env("TETHER_DATA_DIR", data.path())
        .env("TETHER_LISTEN", format!("0.0.0.0:{port}"))
        .env("TETHER_PUBLIC_URL", format!("ws://127.0.0.1:{port}"))
        .env_remove("TETHER_RELAY_KEY");
    command
}

fn output(data: &Scratch, port: u16, arguments: &[&str]) -> Output {
    command(data, port, arguments).output().unwrap()
}

fn serve(data: &Scratch) -> (Running, u16) {
    let port = TcpListener::bind("127.0.0.1:0")
        .unwrap()
        .local_addr()
        .unwrap()
        .port();
    let mut child = command(data, port, &[])
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let lines = BufReader::new(child.stdout.take().unwrap()).lines();
    std::thread::spawn(move || lines.for_each(drop));
    let started = Instant::now();
    while TcpStream::connect(("127.0.0.1", port)).is_err() {
        assert!(started.elapsed() < Duration::from_secs(10), "no relay");
        std::thread::sleep(Duration::from_millis(20));
    }
    (Running(child), port)
}

#[tokio::test]
async fn an_agent_code_opens_one_channel_until_it_is_removed() {
    let data = Scratch::new();
    let (_relay, port) = serve(&data);

    let made = output(&data, port, &["agent"]);
    assert!(made.status.success(), "{made:?}");
    let printed = String::from_utf8(made.stdout).unwrap();
    assert!(printed.starts_with("tether-agent:1:"), "{printed}");
    let code = AgentCode::parse(&printed).unwrap();
    let url = format!("ws://127.0.0.1:{port}/");
    let (_desktop, present) = join(&url, Role::Desktop, code.channel, &code.token).await;
    assert!(!present);

    let hint = String::from_utf8(made.stderr).unwrap();
    let channel = hint.trim().rsplit(' ').next().unwrap().to_owned();
    let removed = output(&data, port, &["remove", &channel]);
    assert!(removed.status.success(), "{removed:?}");
    let mut client = Client::open(&url).await;
    client
        .request(&join_request(Role::Desktop, code.channel, &code.token))
        .await;
    client.refused(Refusal::Refused).await;
}

#[test]
fn an_agent_code_needs_a_running_relay() {
    let data = Scratch::new();
    let refused = output(&data, 9, &["agent"]);
    assert!(!refused.status.success());
    assert!(refused.stdout.is_empty());
}
