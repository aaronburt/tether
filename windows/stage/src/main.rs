mod phone;
mod pictures;

use axum::{Router, extract::Path, http::StatusCode, routing::get};
use phone::{Cue, Phone};
use tether_core::SetupKey;
use tether_link::Pairing;
use tether_native_engine::Identity;
use tether_relay::{Limits, Relay};
use tokio::{net::TcpListener, sync::broadcast};

const PROFILE: &str = "stage";
const INSTALLED_VAULT: &str = "Tether";
const ADDRESS: &str = "127.0.0.1:47800";

type Problem = Box<dyn std::error::Error + Send + Sync>;

#[cfg(windows)]
fn save(vault: &str, pairing: &Pairing) -> Result<(), Problem> {
    Ok(tether_link::Vault::new(vault).save(pairing)?)
}

#[cfg(not(windows))]
fn save(_: &str, _: &Pairing) -> Result<(), Problem> {
    Err("the stage saves its pairing in Windows Credential Manager, so it needs Windows".into())
}

fn vaults() -> Result<Vec<String>, Problem> {
    let mut vaults = vec![Identity::new(Some(PROFILE))?.vault];
    if std::env::args().any(|word| word == "--replace-installed-pairing") {
        vaults.push(INSTALLED_VAULT.into());
    }
    Ok(vaults)
}

fn controls(cues: broadcast::Sender<Cue>) -> Router {
    Router::new().route(
        "/stage/{cue}",
        get(move |Path(name): Path<String>| async move {
            let cue = match name.as_str() {
                "notify" => Cue::Notify,
                "call" => Cue::Call,
                "call-ends" => Cue::CallEnds,
                _ => return StatusCode::NOT_FOUND,
            };
            match cues.send(cue) {
                Ok(_) => StatusCode::NO_CONTENT,
                Err(_) => StatusCode::SERVICE_UNAVAILABLE,
            }
        }),
    )
}

#[tokio::main]
async fn main() -> Result<(), Problem> {
    let vaults = vaults()?;
    let data = std::env::temp_dir().join(format!("tether-stage-{}", std::process::id()));
    let relay = Relay::open(&data, Limits::default())?;
    let (cues, _) = broadcast::channel(16);
    let listener = TcpListener::bind(ADDRESS).await?;
    let router = relay.router(None).merge(controls(cues.clone()));
    let serving = tokio::spawn(async move { axum::serve(listener, router).await });

    for vault in vaults {
        let (channel, token) = relay
            .add(&vault)
            .map_err(|problem| format!("the relay gave no setup key: {problem:?}"))?;
        let pairing = Pairing::create(&SetupKey {
            relay: format!("ws://{ADDRESS}/"),
            channel,
            token,
        })
        .await?;
        save(&vault, &pairing)?;
        tokio::spawn(Phone::new(&pairing).run(cues.clone()));
        println!("paired {vault}");
    }
    println!("ready");
    serving.await??;
    Ok(())
}
