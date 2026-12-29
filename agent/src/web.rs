use std::{
    net::{IpAddr, Ipv4Addr, SocketAddr},
    sync::Arc,
};

use axum::{
    Json, Router,
    extract::{ConnectInfo, Request, State},
    http::{HeaderMap, HeaderValue, Method, StatusCode, header},
    middleware::{self, Next},
    response::{Html, IntoResponse, Response},
    routing::{get, post},
};
use qrcode::{QrCode, render::svg};
use serde::{Deserialize, Serialize};
use tether_core::ChannelId;

use crate::agent::{Agent, Shared, Stage};

const INGRESS_PROXY: IpAddr = IpAddr::V4(Ipv4Addr::new(172, 30, 32, 2));

#[derive(Debug, Clone, Copy)]
pub enum Access {
    Ingress,
    LocalOnly,
}

#[derive(Serialize)]
struct View {
    stage: &'static str,
    qr: Option<String>,
    link: String,
    shared: Option<Shared>,
}

#[derive(Deserialize)]
struct SetUp {
    setup: String,
}

#[derive(Deserialize)]
struct Forget {
    without_relay: bool,
}

#[derive(Deserialize)]
struct Rename {
    channel: ChannelId,
    label: String,
}

#[derive(Deserialize)]
struct Remove {
    channel: ChannelId,
}

pub fn app(agent: Arc<Agent>, access: Access) -> Router {
    Router::new()
        .route("/", get(|| async { Html(include_str!("page.html")) }))
        .route("/state", get(state))
        .route("/setup", post(set_up))
        .route("/forget", post(forget))
        .route("/devices", post(devices))
        .route("/devices/rename", post(rename))
        .route("/devices/remove", post(remove))
        .layer(middleware::from_fn_with_state(access, guard))
        .with_state(agent)
}

fn local_host(headers: &HeaderMap) -> bool {
    let Some(host) = headers
        .get(header::HOST)
        .and_then(|value| value.to_str().ok())
    else {
        return false;
    };
    let name = match host.rsplit_once(':') {
        Some((name, port)) if port.parse::<u16>().is_ok() => name,
        _ => host,
    };
    matches!(name, "localhost" | "127.0.0.1" | "[::1]")
}

async fn guard(
    State(access): State<Access>,
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
    request: Request,
    next: Next,
) -> Response {
    let allowed = match access {
        Access::Ingress => peer.ip() == INGRESS_PROXY,
        Access::LocalOnly => peer.ip().is_loopback() && local_host(request.headers()),
    };
    let forged = request.method() != Method::GET && !request.headers().contains_key("x-tether");
    if !allowed || forged {
        return StatusCode::FORBIDDEN.into_response();
    }
    let mut response = next.run(request).await;
    response
        .headers_mut()
        .insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    response
}

async fn state(State(agent): State<Arc<Agent>>) -> Response {
    let overview = agent.overview();
    let (stage, qr) = match overview.stage {
        Stage::NeedsSetup => ("setup", None),
        Stage::NeedsPhone { code } => (
            "scan",
            QrCode::new(code)
                .ok()
                .map(|code| code.render::<svg::Color>().min_dimensions(320, 320).build()),
        ),
        Stage::Paired => ("paired", None),
    };
    Json(View {
        stage,
        qr,
        link: overview.link,
        shared: overview.shared,
    })
    .into_response()
}

async fn set_up(State(agent): State<Arc<Agent>>, Json(body): Json<SetUp>) -> Response {
    match agent.set_up(&body.setup).await {
        Ok(()) => StatusCode::NO_CONTENT.into_response(),
        Err(why) => (StatusCode::BAD_REQUEST, why).into_response(),
    }
}

async fn forget(State(agent): State<Arc<Agent>>, Json(body): Json<Forget>) -> Response {
    match agent.forget(body.without_relay).await {
        Ok(()) => StatusCode::NO_CONTENT.into_response(),
        Err(why) => (StatusCode::BAD_GATEWAY, why).into_response(),
    }
}

async fn devices(State(agent): State<Arc<Agent>>) -> Response {
    match agent.devices().await {
        Ok(devices) => Json(devices).into_response(),
        Err(why) => (StatusCode::BAD_GATEWAY, why).into_response(),
    }
}

async fn rename(State(agent): State<Arc<Agent>>, Json(body): Json<Rename>) -> Response {
    match agent.rename_device(body.channel, &body.label).await {
        Ok(()) => StatusCode::NO_CONTENT.into_response(),
        Err(why) => (StatusCode::BAD_GATEWAY, why).into_response(),
    }
}

async fn remove(State(agent): State<Arc<Agent>>, Json(body): Json<Remove>) -> Response {
    match agent.remove_device(body.channel).await {
        Ok(()) => StatusCode::NO_CONTENT.into_response(),
        Err(why) => (StatusCode::BAD_GATEWAY, why).into_response(),
    }
}
