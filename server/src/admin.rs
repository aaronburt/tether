use std::sync::Arc;

use axum::{
    Json, Router,
    extract::State,
    http::{HeaderValue, StatusCode, header},
    middleware,
    response::{Html, IntoResponse, Response},
    routing::{get, post},
};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use tether_core::{ChannelId, ChannelSummary, Refusal, Secret, SetupString};

use crate::Relay;

pub const MIN_ADMIN_PASSWORD: usize = 16;

const PAGE: &str = include_str!("admin.html");
const POLICY: &str = "default-src 'none'; script-src 'unsafe-inline'; style-src 'unsafe-inline'; \
    connect-src 'self'; base-uri 'none'; form-action 'none'; frame-ancestors 'none'";

pub struct Admin {
    pub password: String,
    pub public_url: Option<String>,
}

struct Console {
    relay: Arc<Relay>,
    password_hash: Secret,
    setup: Option<String>,
}

#[derive(Deserialize)]
struct SignIn {
    password: String,
}

#[derive(Deserialize)]
struct Rename {
    password: String,
    channel: ChannelId,
    label: String,
}

#[derive(Deserialize)]
struct Remove {
    password: String,
    channel: ChannelId,
}

#[derive(Serialize)]
struct Overview {
    setup: Option<String>,
    channels: Vec<ChannelSummary>,
}

fn digest(password: &str) -> Secret {
    Secret::from_bytes(Sha256::digest(password.as_bytes()).into())
}

pub(crate) fn routes(relay: Arc<Relay>, relay_key: &Secret, admin: Admin) -> Router {
    let setup = admin.public_url.and_then(|url| {
        let code = SetupString {
            relay: url,
            relay_key: relay_key.clone(),
        }
        .encode();
        SetupString::parse(&code).is_ok().then_some(code)
    });
    let console = Arc::new(Console {
        relay,
        password_hash: digest(&admin.password),
        setup,
    });
    Router::new()
        .route("/admin", get(|| async { Html(PAGE) }))
        .route("/admin/api/list", post(list))
        .route("/admin/api/rename", post(rename))
        .route("/admin/api/remove", post(remove))
        .layer(middleware::map_response(harden))
        .with_state(console)
}

async fn harden(mut response: Response) -> Response {
    let headers = response.headers_mut();
    headers.insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    headers.insert(
        header::CONTENT_SECURITY_POLICY,
        HeaderValue::from_static(POLICY),
    );
    headers.insert(
        header::REFERRER_POLICY,
        HeaderValue::from_static("no-referrer"),
    );
    response
}

impl Console {
    fn sign_in(&self, password: &str) -> Result<(), StatusCode> {
        if digest(password) == self.password_hash {
            return Ok(());
        }
        tracing::warn!("admin sign-in refused");
        Err(StatusCode::UNAUTHORIZED)
    }
}

fn status(refusal: Refusal) -> StatusCode {
    match refusal {
        Refusal::BadRequest => StatusCode::BAD_REQUEST,
        _ => StatusCode::NOT_FOUND,
    }
}

async fn list(State(console): State<Arc<Console>>, Json(body): Json<SignIn>) -> Response {
    if let Err(denied) = console.sign_in(&body.password) {
        return denied.into_response();
    }
    Json(Overview {
        setup: console.setup.clone(),
        channels: console.relay.summaries(),
    })
    .into_response()
}

async fn rename(
    State(console): State<Arc<Console>>,
    Json(body): Json<Rename>,
) -> Result<StatusCode, StatusCode> {
    console.sign_in(&body.password)?;
    console
        .relay
        .rename(body.channel, &body.label)
        .map_err(status)?;
    Ok(StatusCode::NO_CONTENT)
}

async fn remove(
    State(console): State<Arc<Console>>,
    Json(body): Json<Remove>,
) -> Result<StatusCode, StatusCode> {
    console.sign_in(&body.password)?;
    console.relay.remove(body.channel).map_err(status)?;
    Ok(StatusCode::NO_CONTENT)
}
