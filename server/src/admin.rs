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
use tether_core::{ChannelId, Refusal, Secret, SetupKey};

use crate::{ChannelSummary, Shared};

pub const MIN_ADMIN_PASSWORD: usize = 16;

const PAGE: &str = include_str!("admin.html");
const POLICY: &str = "default-src 'none'; script-src 'unsafe-inline'; style-src 'unsafe-inline'; \
    connect-src 'self'; base-uri 'none'; form-action 'none'; frame-ancestors 'none'";

pub struct Admin {
    pub password: String,
    pub public_url: Option<String>,
}

struct Console {
    relay: Arc<Shared>,
    password_hash: Secret,
    public_url: Option<String>,
}

#[derive(Deserialize)]
struct SignIn {
    password: String,
}

#[derive(Deserialize)]
struct Add {
    password: String,
    label: String,
}

#[derive(Serialize)]
struct Added {
    code: String,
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
    channels: Vec<ChannelSummary>,
}

fn code_for(relay: &str, channel: ChannelId, token: Secret) -> Option<String> {
    let code = SetupKey {
        relay: relay.to_owned(),
        channel,
        token,
    }
    .encode();
    SetupKey::parse(&code).is_ok().then_some(code)
}

fn digest(password: &str) -> Secret {
    Secret::from_bytes(Sha256::digest(password.as_bytes()).into())
}

pub(crate) fn routes(relay: Arc<Shared>, admin: Admin) -> Router {
    let console = Arc::new(Console {
        relay,
        password_hash: digest(&admin.password),
        public_url: admin.public_url.filter(|url| {
            code_for(
                url,
                ChannelId::from_bytes([0; 16]),
                Secret::from_bytes([0; 32]),
            )
            .is_some()
        }),
    });
    Router::new()
        .route("/admin", get(|| async { Html(PAGE) }))
        .route("/admin/api/list", post(list))
        .route("/admin/api/add", post(add))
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
        Refusal::Full => StatusCode::INSUFFICIENT_STORAGE,
        _ => StatusCode::NOT_FOUND,
    }
}

async fn list(State(console): State<Arc<Console>>, Json(body): Json<SignIn>) -> Response {
    if let Err(denied) = console.sign_in(&body.password) {
        return denied.into_response();
    }
    Json(Overview {
        channels: console.relay.summaries(),
    })
    .into_response()
}

async fn add(
    State(console): State<Arc<Console>>,
    Json(body): Json<Add>,
) -> Result<Json<Added>, StatusCode> {
    console.sign_in(&body.password)?;
    let url = console.public_url.as_deref().ok_or(StatusCode::CONFLICT)?;
    let (channel, token) = console.relay.add(&body.label).map_err(status)?;
    let code = code_for(url, channel, token).ok_or(StatusCode::CONFLICT)?;
    Ok(Json(Added { code }))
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
