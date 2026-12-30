//! A small fake Huawei HiLink modem used by integration tests.
//! It mirrors the behaviours of real firmware: single active session, rotating
//! verification tokens, SCRAM challenge/authentication and legacy endpoints.

#![allow(dead_code)]

use std::collections::HashMap;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, Mutex};

use axum::extract::State;
use axum::http::{HeaderMap, HeaderValue, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::Router;
use serde_json::json;

use signal_finder::modem::scram;

pub const PASSWORD: &str = "s3cret.pw";
pub const SALT: &str = "ef0d6b666319cbb6d15558843e3f8636c35e72a01dc08c224c4aef4056a86934";
pub const ITERS: u32 = 1000;

pub const SIGNAL_XML: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<response><pci>495</pci><cell_id>0092872-013</cell_id><rsrq>-11.0dB</rsrq><rsrp>-92dBm</rsrp>
<rssi>-59dBm</rssi><sinr>2dB</sinr><dlbandwidth>20MHz</dlbandwidth><earfcn>DL:1500 UL:19500</earfcn>
<band>3</band><nei_cellid>No1:254No2:495No3:17</nei_cellid><plmn>43211</plmn><transmode>TM[4]</transmode>
<enodeb_id>0092872</enodeb_id><cqi0>7</cqi0><nrcqi0>10</nrcqi0><nrdlbandwidth>100MHz</nrdlbandwidth>
<nrearfcn>DL:650000 UL:650000</nrearfcn><nrsinr>11dB</nrsinr><nrrsrp>-98dBm</nrrsrp>
<nrrsrq>-10.0dB</nrrsrq><nrrank>2</nrrank></response>"#;

pub const STATUS_XML: &str = r#"<response><ConnectionStatus>901</ConnectionStatus><EndcStatus>1</EndcStatus>
<SignalIconNr>4</SignalIconNr><CurrentNetworkType>19</CurrentNetworkType><SimStatus>1</SimStatus></response>"#;

pub const INFO_XML: &str = r#"<response><DeviceName>HUAWEI N5368X</DeviceName><SerialNumber>ABCDEFGH1234</SerialNumber>
<Imei>864067050696180</Imei><HardwareVersion>WDUCCPR0LNR</HardwareVersion><SoftwareVersion>10.0.5.2(H1SP9C43)</SoftwareVersion>
<WebUIVersion>WEBUI 10.0.5.1</WebUIVersion><ProductFamily>LTE</ProductFamily><workmode>LTE</workmode>
<Classify>cpe</Classify><Mccmnc>43235</Mccmnc><uptime>6691</uptime></response>"#;

pub const TRAFFIC_XML: &str = r#"<response><CurrentConnectTime>6638</CurrentConnectTime><CurrentUpload>2083602498</CurrentUpload>
<CurrentDownload>101661572905</CurrentDownload><CurrentDownloadRate>27546897</CurrentDownloadRate>
<CurrentUploadRate>385797</CurrentUploadRate><TotalDownload>101661572905</TotalDownload>
<TotalUpload>2083602498</TotalUpload></response>"#;

pub const MONTH_XML: &str = r#"<response><CurrentMonthDownload>101661572905</CurrentMonthDownload>
<CurrentMonthUpload>2083602498</CurrentMonthUpload><CurrentDayUsed>103745175403</CurrentDayUsed>
<MonthLastClearTime>2026-12-29</MonthLastClearTime></response>"#;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    Scram,
    LegacySha256,
    LegacyPlain,
    None,
}

#[derive(Clone, Debug)]
pub struct Session {
    pub token: String,
    pub pending_first: Option<String>,
    pub pending_final: Option<String>,
}

pub struct FakeState {
    pub mode: Mutex<Mode>,
    pub sessions: Mutex<HashMap<String, Session>>,
    pub active_sid: Mutex<Option<String>>,
    pub counter: AtomicU32,
    pub logins: AtomicU32,
    pub data_gets: AtomicU32,
    pub last_signal_token: Mutex<Option<String>>,
}

pub struct FakeModem {
    pub state: Arc<FakeState>,
    pub port: u16,
    pub handle: tokio::task::JoinHandle<()>,
}

impl Drop for FakeModem {
    fn drop(&mut self) {
        self.handle.abort();
    }
}

impl FakeModem {
    pub async fn start(mode: Mode) -> Self {
        let state = Arc::new(FakeState {
            mode: Mutex::new(mode),
            sessions: Mutex::new(HashMap::new()),
            active_sid: Mutex::new(None),
            counter: AtomicU32::new(0),
            logins: AtomicU32::new(0),
            data_gets: AtomicU32::new(0),
            last_signal_token: Mutex::new(None),
        });
        let app = Router::new()
            .route("/api/webserver/SesTokInfo", get(ses_tok))
            .route("/api/user/challenge_login", post(challenge_login))
            .route("/api/user/authentication_login", post(authentication_login))
            .route("/api/user/login", post(legacy_login))
            .route("/api/device/signal", get(signal))
            .route("/api/monitoring/status", get(status))
            .route("/api/device/information", get(information))
            .route("/api/monitoring/traffic-statistics", get(traffic))
            .route("/api/monitoring/month_statistics", get(month))
            .fallback(not_found)
            .with_state(state.clone());
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = listener.local_addr().unwrap().port();
        let handle = tokio::spawn(async move {
            let _ = axum::serve(listener, app).await;
        });
        Self { state, port, handle }
    }

    pub fn steal_session(&self) {
        *self.state.active_sid.lock().unwrap() = Some("someone-else".to_string());
    }

    pub fn set_mode(&self, mode: Mode) {
        *self.state.mode.lock().unwrap() = mode;
    }
}

fn next_token(state: &FakeState) -> String {
    let n = state.counter.fetch_add(1, Ordering::SeqCst);
    format!("tok-{n}")
}

fn cookie_sid(headers: &HeaderMap) -> Option<String> {
    let raw = headers.get("cookie")?.to_str().ok()?;
    for part in raw.split(';') {
        let part = part.trim();
        if let Some(v) = part.strip_prefix("SessionID=") {
            return Some(v.to_string());
        }
    }
    None
}

fn xml(body: &str) -> Response {
    (
        StatusCode::OK,
        [(axum::http::header::CONTENT_TYPE, "text/html; charset=utf-8")],
        body.to_string(),
    )
        .into_response()
}

fn xml_with_headers(body: &str, extra: &[(&str, String)]) -> Response {
    let mut resp = xml(body);
    for (k, v) in extra {
        if let Ok(name) = axum::http::header::HeaderName::from_bytes(k.as_bytes()) {
            if let Ok(val) = HeaderValue::from_str(v) {
                resp.headers_mut().insert(name, val);
            }
        }
    }
    resp
}

fn err(code: &str) -> Response {
    xml(&format!("<?xml version=\"1.0\" encoding=\"UTF-8\"?><error><code>{code}</code><message/></error>"))
}

fn xml_tag(body: &str, tag: &str) -> Option<String> {
    let open = format!("<{tag}>");
    let close = format!("</{tag}>");
    let start = body.find(&open)? + open.len();
    let end = body[start..].find(&close)?;
    Some(body[start..start + end].to_string())
}

async fn ses_tok(State(state): State<Arc<FakeState>>, headers: HeaderMap) -> Response {
    let existing = cookie_sid(&headers);
    let (sid, is_new) = {
        let mut sessions = state.sessions.lock().unwrap();
        match existing {
            Some(sid) if sessions.contains_key(&sid) => (sid, false),
            _ => {
                let sid = format!("sid-{}", state.counter.fetch_add(1, Ordering::SeqCst));
                let token = next_token(&state);
                sessions.insert(
                    sid.clone(),
                    Session {
                        token,
                        pending_first: None,
                        pending_final: None,
                    },
                );
                (sid, true)
            }
        }
    };
    let token = {
        let mut sessions = state.sessions.lock().unwrap();
        let s = sessions.get_mut(&sid).unwrap();
        s.token = next_token(&state);
        s.token.clone()
    };
    let body = format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?><response><SesInfo>{sid}</SesInfo><TokInfo>{token}</TokInfo></response>"
    );
    if is_new {
        xml_with_headers(&body, &[("Set-Cookie", format!("SessionID={sid}; path=/; HttpOnly"))])
    } else {
        xml(&body)
    }
}

fn check_post(state: &FakeState, headers: &HeaderMap) -> Result<(String, String), Response> {
    let sid = cookie_sid(headers).ok_or_else(|| err("125002"))?;
    let tok = headers
        .get("__requestverificationtoken")
        .and_then(|v| v.to_str().ok())
        .unwrap_or("");
    let mut sessions = state.sessions.lock().unwrap();
    let Some(sess) = sessions.get_mut(&sid) else {
        return Err(err("125002"));
    };
    if sess.token != tok {
        return Err(err("125003"));
    }
    Ok((sid, sess.token.clone()))
}

async fn challenge_login(State(state): State<Arc<FakeState>>, headers: HeaderMap, body: String) -> Response {
    if *state.mode.lock().unwrap() == Mode::LegacySha256
        || *state.mode.lock().unwrap() == Mode::LegacyPlain
        || *state.mode.lock().unwrap() == Mode::None
    {
        return (StatusCode::NOT_FOUND, "not found").into_response();
    }
    let (sid, _) = match check_post(&state, &headers) {
        Ok(v) => v,
        Err(r) => return r,
    };
    let Some(first) = xml_tag(&body, "firstnonce") else {
        return err("100003");
    };
    let final_nonce = format!("{first}SRV");
    let new_token = next_token(&state);
    {
        let mut sessions = state.sessions.lock().unwrap();
        let sess = sessions.get_mut(&sid).unwrap();
        sess.pending_first = Some(first);
        sess.pending_final = Some(final_nonce.clone());
        sess.token = new_token.clone();
    }
    let body = format!(
        "<response><salt>{SALT}</salt><iterations>{ITERS}</iterations><servernonce>{final_nonce}</servernonce><newType>0</newType></response>"
    );
    xml_with_headers(&body, &[("__RequestVerificationToken", new_token)])
}

async fn authentication_login(State(state): State<Arc<FakeState>>, headers: HeaderMap, body: String) -> Response {
    let (sid, _) = match check_post(&state, &headers) {
        Ok(v) => v,
        Err(r) => return r,
    };
    let (first, final_nonce) = {
        let sessions = state.sessions.lock().unwrap();
        let Some(s) = sessions.get(&sid) else {
            return err("125002");
        };
        match (&s.pending_first, &s.pending_final) {
            (Some(a), Some(b)) => (a.clone(), b.clone()),
            _ => return err("125003"),
        }
    };
    let proof = xml_tag(&body, "clientproof");
    let final_from_body = xml_tag(&body, "finalnonce");
    if final_from_body.as_deref() != Some(final_nonce.as_str()) || proof.is_none() {
        return err("125003");
    }
    let expected = scram::compute_proof(PASSWORD, SALT, ITERS, &first, &final_nonce).unwrap();
    if proof.as_deref() != Some(expected.as_str()) {
        return err("108006");
    }
    state.logins.fetch_add(1, Ordering::SeqCst);
    *state.active_sid.lock().unwrap() = Some(sid.clone());
    let one = next_token(&state);
    let two = next_token(&state);
    {
        let mut sessions = state.sessions.lock().unwrap();
        let sess = sessions.get_mut(&sid).unwrap();
        sess.token = one.clone();
        sess.pending_first = None;
        sess.pending_final = None;
    }
    let body = "<response><serversignature>sig</serversignature></response>";
    xml_with_headers(
        body,
        &[
            ("__RequestVerificationTokenone", one.clone()),
            ("__RequestVerificationTokentwo", two.clone()),
            ("__RequestVerificationToken", format!("{one}#{two}")),
        ],
    )
}

async fn legacy_login(State(state): State<Arc<FakeState>>, headers: HeaderMap, body: String) -> Response {
    let mode = *state.mode.lock().unwrap();
    if mode != Mode::LegacySha256 && mode != Mode::LegacyPlain {
        return (StatusCode::NOT_FOUND, "not found").into_response();
    }
    let (sid, _) = match check_post(&state, &headers) {
        Ok(v) => v,
        Err(r) => return r,
    };
    use base64::Engine;
    let b64 = base64::engine::general_purpose::STANDARD;
    let expected = if mode == Mode::LegacySha256 {
        b64.encode(hex::encode(scram::sha256(PASSWORD.as_bytes())).as_bytes())
    } else {
        b64.encode(PASSWORD.as_bytes())
    };
    if xml_tag(&body, "Password").as_deref() != Some(expected.as_str()) {
        return err("108006");
    }
    state.logins.fetch_add(1, Ordering::SeqCst);
    *state.active_sid.lock().unwrap() = Some(sid.clone());
    let new_token = next_token(&state);
    {
        let mut sessions = state.sessions.lock().unwrap();
        let sess = sessions.get_mut(&sid).unwrap();
        sess.token = new_token.clone();
    }
    xml_with_headers(
        "<response><login>ok</login></response>",
        &[("__RequestVerificationToken", new_token)],
    )
}

fn check_get(state: &FakeState, headers: &HeaderMap) -> Result<(), Response> {
    let sid = cookie_sid(headers).ok_or_else(|| err("125002"))?;
    if state.active_sid.lock().unwrap().as_deref() != Some(sid.as_str()) {
        return Err(err("125002"));
    }
    {
        let sessions = state.sessions.lock().unwrap();
        let Some(sess) = sessions.get(&sid) else {
            return Err(err("125002"));
        };
        let tok = headers
            .get("__requestverificationtoken")
            .and_then(|v| v.to_str().ok())
            .unwrap_or("");
        if sess.token != tok {
            return Err(err("125003"));
        }
    }
    Ok(())
}

async fn signal(State(state): State<Arc<FakeState>>, headers: HeaderMap) -> Response {
    if let Err(r) = check_get(&state, &headers) {
        return r;
    }
    state.data_gets.fetch_add(1, Ordering::SeqCst);
    if let Some(t) = headers.get("__requestverificationtoken").and_then(|v| v.to_str().ok()) {
        *state.last_signal_token.lock().unwrap() = Some(t.to_string());
    }
    xml(SIGNAL_XML)
}

async fn status(State(state): State<Arc<FakeState>>, headers: HeaderMap) -> Response {
    if let Err(r) = check_get(&state, &headers) {
        return r;
    }
    xml(STATUS_XML)
}

async fn information(State(state): State<Arc<FakeState>>, headers: HeaderMap) -> Response {
    if let Err(r) = check_get(&state, &headers) {
        return r;
    }
    xml(INFO_XML)
}

async fn traffic(State(state): State<Arc<FakeState>>, headers: HeaderMap) -> Response {
    if let Err(r) = check_get(&state, &headers) {
        return r;
    }
    xml(TRAFFIC_XML)
}

async fn month(State(state): State<Arc<FakeState>>, headers: HeaderMap) -> Response {
    if let Err(r) = check_get(&state, &headers) {
        return r;
    }
    xml(MONTH_XML)
}

async fn not_found() -> Response {
    (StatusCode::NOT_FOUND, axum::Json(json!({"error": "not found"}))).into_response()
}
