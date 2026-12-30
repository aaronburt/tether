use std::{
    env, fs,
    net::SocketAddr,
    path::{Path, PathBuf},
    process::ExitCode,
    time::Duration,
};

use serde::Deserialize;
use tether_agent::{Access, Agent, Broker, Store, app, serve};
use tether_link::Timing;
use tokio::sync::mpsc;

const MINUTE: Duration = Duration::from_secs(60);

#[derive(Default, Deserialize)]
#[serde(default)]
struct Options {
    mqtt_host: Option<String>,
    mqtt_port: Option<u16>,
    mqtt_username: Option<String>,
    mqtt_password: Option<String>,
}

fn variable(name: &str) -> Option<String> {
    env::var(name).ok().filter(|value| !value.is_empty())
}

fn options(data: &Path) -> Result<Option<Options>, String> {
    match fs::read(data.join("options.json")) {
        Ok(bytes) => serde_json::from_slice(&bytes)
            .map(Some)
            .map_err(|_| "options.json is damaged".into()),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(error.to_string()),
    }
}

async fn run() -> Result<(), String> {
    let data = PathBuf::from(variable("TETHER_DATA_DIR").unwrap_or_else(|| "data".into()));
    let (access, options) = match options(&data)? {
        Some(options) => (Access::Ingress, options),
        None => (
            Access::LocalOnly,
            Options {
                mqtt_host: variable("TETHER_MQTT_HOST"),
                mqtt_port: variable("TETHER_MQTT_PORT").and_then(|port| port.parse().ok()),
                mqtt_username: variable("TETHER_MQTT_USERNAME"),
                mqtt_password: variable("TETHER_MQTT_PASSWORD"),
            },
        ),
    };
    let filled = |value: Option<String>| value.filter(|value| !value.is_empty());
    let broker = Broker {
        host: filled(options.mqtt_host).unwrap_or_else(|| "core-mosquitto".into()),
        port: options.mqtt_port.unwrap_or(1883),
        username: filled(options.mqtt_username),
        password: filled(options.mqtt_password),
    };
    let listen: SocketAddr = variable("TETHER_AGENT_LISTEN")
        .unwrap_or_else(|| match access {
            Access::Ingress => "0.0.0.0:8099".into(),
            Access::LocalOnly => "127.0.0.1:8099".into(),
        })
        .parse()
        .map_err(|_| "TETHER_AGENT_LISTEN must look like 127.0.0.1:8099")?;
    let store = Store::new(&data).map_err(|error| error.to_string())?;
    let (publications, queued) = mpsc::channel(512);
    let agent = Agent::open(store, publications, Timing::default(), MINUTE)
        .map_err(|error| error.to_string())?;
    let listener = tokio::net::TcpListener::bind(listen)
        .await
        .map_err(|error| error.to_string())?;
    tracing::info!(%listen, "the setup page is ready");
    tokio::spawn(serve(broker, agent.clone(), queued));
    let service = app(agent, access).into_make_service_with_connect_info::<SocketAddr>();
    let page = axum::serve(listener, service);
    let stopped = async {
        #[cfg(unix)]
        {
            use tokio::signal::unix::{SignalKind, signal};
            if let Ok(mut terminate) = signal(SignalKind::terminate()) {
                tokio::select! {
                    _ = terminate.recv() => {}
                    _ = tokio::signal::ctrl_c() => {}
                }
                return;
            }
        }
        let _ = tokio::signal::ctrl_c().await;
    };
    tokio::select! {
        served = page => served.map_err(|error| error.to_string()),
        () = stopped => Ok(()),
    }
}

#[tokio::main]
async fn main() -> ExitCode {
    tracing_subscriber::fmt()
        .with_env_filter(tracing_subscriber::EnvFilter::new("tether_agent=info"))
        .init();
    match run().await {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("tether-agent: {error}");
            ExitCode::FAILURE
        }
    }
}
