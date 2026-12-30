use std::{env, net::SocketAddr, path::PathBuf, process::ExitCode};

use tether_relay::{Admin, Limits, MIN_ADMIN_PASSWORD, Relay};

fn variable(name: &str) -> Option<String> {
    env::var(name).ok().filter(|value| !value.is_empty())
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

async fn run() -> Result<(), String> {
    let data_dir = PathBuf::from(variable("TETHER_DATA_DIR").unwrap_or_else(|| "data".into()));
    match env::args().nth(1) {
        Some(other) => Err(format!(
            "unknown command {other}; add devices on the /admin page"
        )),
        None => serve(data_dir).await,
    }
}

fn admin() -> Result<Option<Admin>, String> {
    let Some(password) = variable("TETHER_ADMIN_PASSWORD") else {
        tracing::warn!("set TETHER_ADMIN_PASSWORD to add devices on the /admin page");
        return Ok(None);
    };
    if password.chars().count() < MIN_ADMIN_PASSWORD {
        return Err(format!(
            "TETHER_ADMIN_PASSWORD must be at least {MIN_ADMIN_PASSWORD} characters"
        ));
    }
    tracing::info!("the admin page is on at /admin");
    Ok(Some(Admin {
        password,
        public_url: variable("TETHER_PUBLIC_URL"),
    }))
}

async fn serve(data_dir: PathBuf) -> Result<(), String> {
    tracing_subscriber::fmt()
        .with_env_filter(tracing_subscriber::EnvFilter::new("tether_relay=info"))
        .init();
    let listen: SocketAddr = variable("TETHER_LISTEN")
        .unwrap_or_else(|| "0.0.0.0:8080".into())
        .parse()
        .map_err(|_| "TETHER_LISTEN must look like 0.0.0.0:8080")?;
    let admin = admin()?;
    let router = Relay::open(&data_dir, Limits::default())
        .map_err(|error| error.to_string())?
        .router(admin);
    let listener = tokio::net::TcpListener::bind(listen)
        .await
        .map_err(|error| error.to_string())?;
    tracing::info!(%listen, "relay listening");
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
