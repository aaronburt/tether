mod phone;
mod pictures;
mod secure;
mod sound;
mod video;

use axum::{Router, extract::Path, http::StatusCode, routing::get};
use phone::{Cue, Phone, Words};
use secure::Secure;
use tether_core::SetupKey;
use tether_link::Pairing;
use tether_native_engine::Identity;
use tether_relay::{Limits, Relay};
use tokio::{net::TcpListener, sync::broadcast};

const PROFILE: &str = "stage";
const PREVIOUS_APP: &str = "Tether";
const ADDRESS: &str = "127.0.0.1:47800";
const SECURE_ADDRESS: &str = "127.0.0.1:47801";
const SECURE_RELAY: &str = "wss://localhost:47801/";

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
    let mut vaults = vec![Identity::new(Some(PROFILE))?.entry];
    if std::env::args().any(|word| word == "--replace-installed-pairing") {
        vaults.push(PREVIOUS_APP.into());
    }
    Ok(vaults)
}

fn setup_key(relay: &Relay, name: &str, address: &str) -> Result<SetupKey, Problem> {
    let (channel, token) = relay
        .add(name)
        .map_err(|problem| format!("the relay gave no setup key: {problem:?}"))?;
    Ok(SetupKey {
        relay: address.into(),
        channel,
        token,
    })
}

fn controls(
    cues: broadcast::Sender<Cue>,
    relay: Relay,
    certificate: String,
    typed: Words,
    copied: Words,
    loud: Words,
    position: Words,
) -> Router {
    let key = move || async move {
        setup_key(&relay, "A second PC", SECURE_RELAY)
            .map(|key| key.encode())
            .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)
    };
    Router::new()
        .route("/stage/setup-key", get(key))
        .route(
            "/stage/certificate",
            get(move || async move { certificate }),
        )
        .route(
            "/stage/typed",
            get(move || async move { typed.lock().expect("typed text").clone() }),
        )
        .route(
            "/stage/copied",
            get(move || async move { copied.lock().expect("copied text").clone() }),
        )
        .route(
            "/stage/volume",
            get(move || async move { loud.lock().expect("volume").clone() }),
        )
        .route(
            "/stage/position",
            get(move || async move { position.lock().expect("position").clone() }),
        )
        .route(
            "/stage/{cue}",
            get(move |Path(name): Path<String>| async move {
                let cue = match name.as_str() {
                    "notify" => Cue::Notify,
                    "call" => Cue::Call,
                    "call-ends" => Cue::CallEnds,
                    "file" => Cue::File,
                    "copy" => Cue::Copy,
                    "sound" => Cue::Sound,
                    "sound-ends" => Cue::SoundEnds,
                    "live" => Cue::Live,
                    "live-ends" => Cue::LiveEnds,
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
    let (secure, certificate) = Secure::new(TcpListener::bind(SECURE_ADDRESS).await?)?;
    let typed = Words::default();
    let copied = Words::default();
    let loud = Words::default();
    let position = Words::default();
    let router = relay.router(None).merge(controls(
        cues.clone(),
        relay.clone(),
        certificate,
        typed.clone(),
        copied.clone(),
        loud.clone(),
        position.clone(),
    ));
    let secured = relay.router(None);
    tokio::spawn(async move { axum::serve(secure, secured).await });
    let serving = tokio::spawn(async move { axum::serve(listener, router).await });

    for vault in vaults {
        let pairing =
            Pairing::create(&setup_key(&relay, &vault, &format!("ws://{ADDRESS}/"))?).await?;
        save(&vault, &pairing)?;
        let phone = Phone::new(
            &pairing,
            typed.clone(),
            copied.clone(),
            loud.clone(),
            position.clone(),
        );
        tokio::spawn(phone.run(cues.clone()));
        println!("paired {vault}");
    }
    println!("ready");
    serving.await??;
    Ok(())
}
