mod admin;

use std::{env, net::SocketAddr, path::PathBuf, process::ExitCode};

use tether_core::{ChannelId, Secret, SetupString};
use tether_relay::{Limits, app, load_or_create_relay_key};

fn variable(name: &str) -> Option<String> {
    env::var(name).ok().filter(|value| !value.is_empty())
}

fn relay_key(data_dir: &std::path::Path) -> Result<Secret, String> {
    match variable("TETHER_RELAY_KEY") {
        Some(text) => serde_json::from_value(serde_json::Value::String(text))
            .map_err(|_| "TETHER_RELAY_KEY must be 32 bytes in unpadded base64url".into()),
        None => load_or_create_relay_key(data_dir).map_err(|error| error.to_string()),
    }
}

#[tokio::main]
async fn main() -> ExitCode {
    match run().await {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("tether-relay: {error}");
            ExitCode::FAILURE
        }
    }
}

fn public_url() -> Result<String, String> {
    variable("TETHER_PUBLIC_URL")
        .ok_or_else(|| "set TETHER_PUBLIC_URL to the address your devices will use".into())
}

fn listen_address() -> Result<SocketAddr, String> {
    variable("TETHER_LISTEN")
        .unwrap_or_else(|| "0.0.0.0:8080".into())
        .parse()
        .map_err(|_| "TETHER_LISTEN must look like 0.0.0.0:8080".into())
}

async fn run() -> Result<(), String> {
    let data_dir = PathBuf::from(variable("TETHER_DATA_DIR").unwrap_or_else(|| "data".into()));
    match env::args().nth(1).as_deref() {
        Some("setup") => {
            let code = SetupString {
                relay: public_url()?,
                relay_key: relay_key(&data_dir)?,
            }
            .encode();
            SetupString::parse(&code)
                .map_err(|_| "TETHER_PUBLIC_URL must start with wss:// or ws://")?;
            println!("{code}");
            Ok(())
        }
        Some("agent") => {
            let relay = public_url()?;
            let code = admin::new_agent(listen_address()?, &relay, relay_key(&data_dir)?).await?;
            println!("{}", code.encode());
            let id = serde_json::to_value(code.channel).map_err(|error| error.to_string())?;
            eprintln!(
                "To remove this agent later: tether-relay remove {}",
                id.as_str().unwrap_or_default()
            );
            Ok(())
        }
        Some("remove") => {
            let text = env::args()
                .nth(2)
                .ok_or("name the channel to remove: tether-relay remove <channel>")?;
            let channel: ChannelId = serde_json::from_value(serde_json::Value::String(text))
                .map_err(|_| "that is not a channel")?;
            admin::remove(listen_address()?, relay_key(&data_dir)?, channel).await
        }
        Some(other) => Err(format!(
            "unknown command {other}; the commands are setup, agent and remove"
        )),
        None => serve(data_dir).await,
    }
}

async fn serve(data_dir: PathBuf) -> Result<(), String> {
    tracing_subscriber::fmt()
        .with_env_filter(tracing_subscriber::EnvFilter::new("tether_relay=info"))
        .init();
    let listen = listen_address()?;
    let key = relay_key(&data_dir)?;
    let router = app(&data_dir, &key, Limits::default()).map_err(|error| error.to_string())?;
    let listener = tokio::net::TcpListener::bind(listen)
        .await
        .map_err(|error| error.to_string())?;
    tracing::info!(%listen, "relay listening; run `tether-relay setup` for the setup string");
    axum::serve(listener, router)
        .with_graceful_shutdown(stopped())
        .await
        .map_err(|error| error.to_string())
}

async fn stopped() {
    #[cfg(unix)]
    {
        use tokio::signal::unix::{SignalKind, signal};
        let Ok(mut terminate) = signal(SignalKind::terminate()) else {
            return std::future::pending().await;
        };
        tokio::select! {
            _ = terminate.recv() => {}
            _ = tokio::signal::ctrl_c() => {}
        }
    }
    #[cfg(not(unix))]
    let _ = tokio::signal::ctrl_c().await;
    std::process::exit(0);
}
