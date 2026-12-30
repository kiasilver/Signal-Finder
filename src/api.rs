//! HTTP API and embedded web UI.

use std::convert::Infallible;
use std::net::SocketAddr;
use std::sync::Arc;
use std::time::Duration;

use axum::extract::{ConnectInfo, DefaultBodyLimit, Path as AxPath, State};
use axum::http::{header, HeaderMap, HeaderValue, StatusCode};
use axum::response::sse::{Event, KeepAlive, Sse};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use futures_util::stream::{self, StreamExt};
use serde::Deserialize;
use serde_json::{json, Value};
use tokio_stream::wrappers::BroadcastStream;

use crate::config::{normalize_host, Config, ModemConfig, MAX_INTERVAL_MS, MIN_INTERVAL_MS};
use crate::modem::client::{build_http_client, probe_with, ModemClient, ModemError};
use crate::modem::parser::{parse_device_info, parse_signal};
use crate::model::{Place, ServerEvent};
use crate::netinfo::discover_modems;
use crate::state::AppState;

const INDEX_HTML: &str = include_str!("../web/index.html");
const APP_CSS: &str = include_str!("../web/static/app.css");
const APP_JS: &str = include_str!("../web/static/app.js");
const QR_JS: &str = include_str!("../web/static/qr.js");
const MANIFEST: &str = include_str!("../web/manifest.webmanifest");
const SW_JS: &str = include_str!("../web/sw.js");
const ICON_192: &[u8] = include_bytes!("../web/static/icons/icon-192.png");
const ICON_512: &[u8] = include_bytes!("../web/static/icons/icon-512.png");
const ICON_SVG: &str = include_str!("../web/static/icons/icon.svg");
const FONT_ARABIC: &[u8] = include_bytes!("../web/static/fonts/vazirmatn-arabic.woff2");
const FONT_LATIN: &[u8] = include_bytes!("../web/static/fonts/vazirmatn-latin.woff2");

const CSP: &str = "default-src 'self'; script-src 'self'; style-src 'self' 'unsafe-inline'; img-src 'self' data: blob:; font-src 'self'; connect-src 'self'; manifest-src 'self'; worker-src 'self'; base-uri 'none'; form-action 'self'; frame-ancestors 'none'";

pub fn build_router(state: Arc<AppState>) -> Router {
    Router::new()
        .route("/", get(index))
        .route("/index.html", get(index))
        .route("/manifest.webmanifest", get(manifest))
        .route("/sw.js", get(service_worker))
        .route("/favicon.ico", get(favicon))
        .route("/static/{*path}", get(static_asset))
        .route("/api/health", get(health))
        .route("/api/info", get(info))
        .route("/api/live", get(live))
        .route("/api/stream", get(stream))
        .route("/api/places", get(get_places).post(add_place))
        .route("/api/places/delete", post(delete_place))
        .route("/api/setup/probe", post(setup_probe))
        .route("/api/setup/connect", post(setup_connect))
        .fallback(not_found)
        .layer(DefaultBodyLimit::max(64 * 1024))
        .with_state(state)
}

fn with_headers(mut resp: Response, cache: &'static str) -> Response {
    let h = resp.headers_mut();
    h.insert(header::CACHE_CONTROL, HeaderValue::from_static(cache));
    h.insert("x-content-type-options", HeaderValue::from_static("nosniff"));
    h.insert("referrer-policy", HeaderValue::from_static("no-referrer"));
    h.insert("x-frame-options", HeaderValue::from_static("DENY"));
    h.insert(header::CONTENT_SECURITY_POLICY, HeaderValue::from_static(CSP));
    resp
}

fn static_response(body: impl Into<axum::body::Body>, content_type: &'static str) -> Response {
    let mut resp = Response::new(body.into());
    resp.headers_mut().insert(header::CONTENT_TYPE, HeaderValue::from_static(content_type));
    with_headers(resp, "no-cache")
}

async fn index() -> Response {
    static_response(INDEX_HTML, "text/html; charset=utf-8")
}

async fn manifest() -> Response {
    static_response(MANIFEST, "application/manifest+json; charset=utf-8")
}

async fn service_worker() -> Response {
    let mut resp = static_response(SW_JS, "application/javascript; charset=utf-8");
    resp.headers_mut().insert("service-worker-allowed", HeaderValue::from_static("/"));
    resp
}

async fn favicon() -> Response {
    static_response(ICON_192, "image/png")
}

async fn static_asset(AxPath(path): AxPath<String>) -> Response {
    let path = path.trim_start_matches('/');
    match path {
        "app.css" => static_response(APP_CSS, "text/css; charset=utf-8"),
        "app.js" => static_response(APP_JS, "application/javascript; charset=utf-8"),
        "qr.js" => static_response(QR_JS, "application/javascript; charset=utf-8"),
        "fonts/vazirmatn-arabic.woff2" => static_response(FONT_ARABIC, "font/woff2"),
        "fonts/vazirmatn-latin.woff2" => static_response(FONT_LATIN, "font/woff2"),
        "icons/icon.svg" => static_response(ICON_SVG, "image/svg+xml"),
        "icons/icon-192.png" => static_response(ICON_192, "image/png"),
        "icons/icon-512.png" => static_response(ICON_512, "image/png"),
        _ => not_found().await,
    }
}

async fn not_found() -> Response {
    (
        StatusCode::NOT_FOUND,
        [(header::CONTENT_TYPE, "application/json; charset=utf-8")],
        json!({"ok": false, "errorCode": "not_found", "error": "Not found"}).to_string(),
    )
        .into_response()
}

fn api_error(status: StatusCode, code: &str, message: impl Into<String>) -> Response {
    (
        status,
        Json(json!({"ok": false, "errorCode": code, "error": message.into()})),
    )
        .into_response()
}

fn setup_error(err: &ModemError) -> Response {
    let status = match err.code.as_str() {
        "wrong_password" | "locked_out" | "not_huawei" | "unsupported_endpoint" | "protocol" => {
            StatusCode::UNPROCESSABLE_ENTITY
        }
        "timeout" | "unreachable" => StatusCode::BAD_GATEWAY,
        _ => StatusCode::UNPROCESSABLE_ENTITY,
    };
    (
        status,
        Json(json!({
            "ok": false,
            "errorCode": err.code,
            "error": err.message,
            "apiCode": err.api_code,
        })),
    )
        .into_response()
}

/// Rejects DNS-rebinding style requests whose Host header is a foreign domain.
/// Legitimate requests use localhost or one of this machine's LAN IP addresses.
fn host_allowed(state: &AppState, headers: &HeaderMap) -> bool {
    let Some(raw) = headers.get(header::HOST).and_then(|v| v.to_str().ok()) else {
        return true;
    };
    let raw = raw.trim();
    let host = if let Some(rest) = raw.strip_prefix('[') {
        rest.split(']').next().unwrap_or("")
    } else if let Some((h, _port)) = raw.rsplit_once(':') {
        h
    } else {
        raw
    };
    let host = host.to_ascii_lowercase();
    if matches!(host.as_str(), "localhost" | "127.0.0.1" | "::1") {
        return true;
    }
    host.parse::<std::net::Ipv4Addr>()
        .map(|ip| state.args.local_ips.contains(&ip))
        .unwrap_or(false)
}

fn local_only(state: &AppState, addr: SocketAddr, headers: &HeaderMap) -> Option<Response> {
    if !host_allowed(state, headers) {
        return Some(api_error(
            StatusCode::FORBIDDEN,
            "forbidden_host",
            "This Host header is not allowed for setup requests.",
        ));
    }
    if state.client_is_local(addr.ip()) {
        None
    } else {
        Some(api_error(
            StatusCode::FORBIDDEN,
            "local_only",
            "For security, modem settings can only be changed from the computer running Signal Finder.",
        ))
    }
}

async fn health(State(state): State<Arc<AppState>>) -> Json<Value> {
    Json(json!({
        "ok": true,
        "name": "signal-finder",
        "version": env!("CARGO_PKG_VERSION"),
        "history": state.history_len(),
    }))
}

fn display_url(ip: &str, port: u16) -> String {
    if port == 80 {
        format!("http://{ip}")
    } else {
        format!("http://{ip}:{port}")
    }
}

async fn info(
    State(state): State<Arc<AppState>>,
    ConnectInfo(addr): ConnectInfo<SocketAddr>,
) -> Json<Value> {
    let cfg = state.config_snapshot();
    let local = state.client_is_local(addr.ip());
    let lan_ip = state.args.primary_ip.map(|ip| ip.to_string());
    let lan_urls: Vec<String> = lan_ip
        .as_ref()
        .map(|ip| vec![display_url(ip, state.args.port)])
        .unwrap_or_default();
    let lan_url = lan_urls.first().cloned();
    let bin_name = if cfg!(windows) { "SignalFinder.exe" } else { "signal-finder" };
    Json(json!({
        "version": env!("CARGO_PKG_VERSION"),
        "name": "Signal Finder",
        "configured": cfg.is_configured(),
        "modemHost": cfg.modem_label(),
        "port": cfg.modem.port,
        "pollIntervalMs": cfg.interval_ms(),
        "intervalBounds": [MIN_INTERVAL_MS, MAX_INTERVAL_MS],
        "lanIp": lan_ip.clone().unwrap_or_else(|| "127.0.0.1".to_string()),
        "lanAvailable": lan_ip.is_some(),
        "lanPort": state.args.port,
        "lanUrl": lan_url,
        "lanUrls": lan_urls,
        "localUrl": display_url("127.0.0.1", state.args.port),
        "clientIsLocal": local,
        "allowRemoteSetup": state.args.allow_remote_setup,
        "platform": std::env::consts::OS,
        "binary": bin_name,
        "historyCap": crate::state::HISTORY_CAP,
    }))
}

async fn live(State(state): State<Arc<AppState>>) -> Json<Value> {
    let history = state.history_tail(240);
    let sample = history.last().cloned();
    Json(json!({
        "sample": sample,
        "history": history,
        "state": state.snapshot_live(),
    }))
}

fn sse_event(event: ServerEvent) -> Event {
    Event::default()
        .json_data(&event)
        .unwrap_or_else(|_| Event::default().comment("serialization error"))
}

async fn stream(State(state): State<Arc<AppState>>) -> Sse<impl futures_util::Stream<Item = Result<Event, Infallible>>> {
    let rx = state.subscribe();
    let hello = sse_event(ServerEvent::State {
        state: state.snapshot_live(),
    });
    let initial = stream::once(async move { Ok::<Event, Infallible>(hello) });
    let live = BroadcastStream::new(rx).filter_map(|msg| async move {
        match msg {
            Ok(ev) => Some(Ok::<Event, Infallible>(sse_event(ev))),
            Err(_) => None, // lagged client; next events will catch it up
        }
    });
    Sse::new(initial.chain(live))
        .keep_alive(KeepAlive::new().interval(Duration::from_secs(15)).text("keep-alive"))
}

// ---------------- places ----------------

async fn get_places(State(state): State<Arc<AppState>>) -> Json<Value> {
    Json(json!({"places": state.places()}))
}

async fn add_place(State(state): State<Arc<AppState>>, Json(input): Json<Place>) -> Response {
    match state.add_place(input) {
        Ok(places) => Json(json!({"ok": true, "places": places})).into_response(),
        Err(msg) => api_error(StatusCode::BAD_REQUEST, "invalid_place", msg),
    }
}

#[derive(Deserialize)]
struct DeletePlaceReq {
    #[serde(default)]
    id: String,
}

async fn delete_place(
    State(state): State<Arc<AppState>>,
    Json(req): Json<DeletePlaceReq>,
) -> Json<Value> {
    let places = state.delete_place(&req.id);
    Json(json!({"ok": true, "places": places}))
}

// ---------------- setup wizard ----------------

#[derive(Deserialize)]
struct ProbeReq {
    #[serde(default)]
    host: Option<String>,
}

async fn setup_probe(
    State(state): State<Arc<AppState>>,
    ConnectInfo(addr): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
    Json(req): Json<ProbeReq>,
) -> Response {
    if let Some(resp) = local_only(&state, addr, &headers) {
        return resp;
    }
    if let Some(raw) = req.host.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        let (host, port) = match normalize_host(raw) {
            Ok(v) => v,
            Err(e) => return api_error(StatusCode::UNPROCESSABLE_ENTITY, "invalid_host", e),
        };
        let http = build_http_client(Duration::from_millis(2500));
        let result = probe_with(&http, &host, port).await;
        return Json(json!({"ok": true, "candidates": [result]})).into_response();
    }
    let results = discover_modems(&state.args.local_ips).await;
    Json(json!({"ok": true, "candidates": results})).into_response()
}

#[derive(Deserialize)]
struct ConnectReq {
    #[serde(default)]
    host: Option<String>,
    #[serde(default)]
    password: Option<String>,
    #[serde(default)]
    username: Option<String>,
    #[serde(default)]
    interval_ms: Option<u64>,
}

async fn setup_connect(
    State(state): State<Arc<AppState>>,
    ConnectInfo(addr): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
    Json(req): Json<ConnectReq>,
) -> Response {
    if let Some(resp) = local_only(&state, addr, &headers) {
        return resp;
    }
    let existing = state.config_snapshot();
    let host_input = req
        .host
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
        .unwrap_or_else(|| existing.modem.host.clone());
    let (host, port) = match normalize_host(&host_input) {
        Ok(v) => v,
        Err(e) => return api_error(StatusCode::UNPROCESSABLE_ENTITY, "invalid_host", e),
    };
    let username = req
        .username
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
        .unwrap_or_else(|| {
            if existing.modem.username.trim().is_empty() {
                "admin".to_string()
            } else {
                existing.modem.username.clone()
            }
        });

    let same_modem = existing.modem.host.eq_ignore_ascii_case(&host) && existing.modem.port == port;
    let password = match req.password.as_deref().filter(|p| !p.is_empty()) {
        Some(p) => p.to_string(),
        None if same_modem && !existing.modem.password.is_empty() => existing.modem.password.clone(),
        None => {
            return api_error(
                StatusCode::UNPROCESSABLE_ENTITY,
                "password_required",
                "Enter the modem admin password.",
            );
        }
    };
    let interval_ms = req
        .interval_ms
        .unwrap_or(existing.poll_interval_ms)
        .clamp(MIN_INTERVAL_MS, MAX_INTERVAL_MS);

    let mut client = ModemClient::new(&host, port, &username, Duration::from_secs(6));
    if let Err(e) = client.login(&password).await {
        return setup_error(&e);
    }
    let protocol = client.protocol.unwrap_or("unknown").to_string();

    // Pull the first sample + device identity now so the wizard can show the
    // model and confirm that signal endpoints work before saving.
    let mut device = None;
    if let Ok(xml) = client.get_xml("api/device/information").await {
        device = Some(parse_device_info(&xml));
    }
    let signal_xml = match client.get_xml("api/device/signal").await {
        Ok(x) => x,
        Err(e) => return setup_error(&e),
    };
    let status_xml = client.get_xml("api/monitoring/status").await.unwrap_or_default();
    let sample = parse_signal(&signal_xml, &status_xml);

    let cfg = Config {
        modem: ModemConfig {
            host: host.clone(),
            port,
            username,
            password,
        },
        poll_interval_ms: interval_ms,
    };
    if let Err(e) = state.apply_config(cfg) {
        return api_error(
            StatusCode::INTERNAL_SERVER_ERROR,
            "storage_error",
            format!("Could not save configuration: {e}"),
        );
    }

    Json(json!({
        "ok": true,
        "host": host,
        "port": port,
        "protocol": protocol,
        "pollIntervalMs": interval_ms,
        "device": device,
        "sample": sample,
    }))
    .into_response()
}
