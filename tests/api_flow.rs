mod common;

use std::net::{Ipv4Addr, SocketAddr};
use std::sync::Arc;
use std::time::Duration;

use common::{FakeModem, Mode, PASSWORD};
use serde_json::{json, Value};
use signal_finder::api::build_router;
use signal_finder::poller::run_poller;
use signal_finder::state::{AppArgs, AppState};

struct TestApp {
    base: String,
    state: Arc<AppState>,
    http: reqwest::Client,
    server: tokio::task::JoinHandle<()>,
    poller: tokio::task::JoinHandle<()>,
    dir: std::path::PathBuf,
}

impl Drop for TestApp {
    fn drop(&mut self) {
        self.server.abort();
        self.poller.abort();
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

async fn spawn_app() -> TestApp {
    let dir = std::env::temp_dir().join(format!(
        "signal-finder-test-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    let lan_ip = Ipv4Addr::new(192, 168, 8, 102);
    let state = Arc::new(AppState::new(AppArgs {
        data_dir: dir.clone(),
        bind: "127.0.0.1".into(),
        port,
        open_browser: false,
        allow_remote_setup: false,
        local_ips: vec![lan_ip],
        primary_ip: Some(lan_ip),
    }));
    let poller = tokio::spawn(run_poller(state.clone()));
    let app = build_router(state.clone());
    let server = tokio::spawn(async move {
        let _ = axum::serve(
            listener,
            app.into_make_service_with_connect_info::<SocketAddr>(),
        )
        .await;
    });
    let http = reqwest::Client::builder()
        .no_proxy()
        .timeout(Duration::from_secs(5))
        .build()
        .unwrap();
    TestApp {
        base: format!("http://127.0.0.1:{port}"),
        state,
        http,
        server,
        poller,
        dir,
    }
}

async fn get_json(http: &reqwest::Client, url: &str) -> Value {
    let resp = http.get(url).send().await.unwrap();
    let bytes = resp.bytes().await.unwrap();
    serde_json::from_slice(&bytes).unwrap()
}

async fn post_json(http: &reqwest::Client, url: &str, body: &Value) -> (u16, Value) {
    let resp = http
        .post(url)
        .header("content-type", "application/json")
        .body(serde_json::to_vec(body).unwrap())
        .send()
        .await
        .unwrap();
    let status = resp.status().as_u16();
    let bytes = resp.bytes().await.unwrap();
    let value = serde_json::from_slice(&bytes).unwrap_or(Value::Null);
    (status, value)
}

async fn wait_for<F, Fut>(mut check: F) -> Value
where
    F: FnMut() -> Fut,
    Fut: std::future::Future<Output = Option<Value>>,
{
    for _ in 0..60 {
        if let Some(v) = check().await {
            return v;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    panic!("condition was not met in time");
}

#[tokio::test]
async fn setup_connect_poller_and_places_end_to_end() {
    let fake = FakeModem::start(Mode::Scram).await;
    let app = spawn_app().await;

    // First run is unconfigured but the setup endpoints are available locally.
    let info = get_json(&app.http, &format!("{}/api/info", app.base)).await;
    assert_eq!(info["configured"], false);
    assert_eq!(info["clientIsLocal"], true);
    assert_eq!(info["lanUrl"], format!("http://192.168.8.102:{}", app.state.args.port));

    // Probe a specific host.
    let (status, probe) = post_json(
        &app.http,
        &format!("{}/api/setup/probe", app.base),
        &json!({"host": format!("127.0.0.1:{}", fake.port)}),
    )
    .await;
    assert_eq!(status, 200);
    assert_eq!(probe["candidates"][0]["huawei"], true);

    // Invalid host is rejected cleanly.
    let (status, bad) = post_json(
        &app.http,
        &format!("{}/api/setup/connect", app.base),
        &json!({"host": "http://bad host/", "password": "x"}),
    )
    .await;
    assert_eq!(status, 422);
    assert_eq!(bad["errorCode"], "invalid_host");

    // Wrong password: 422, not saved, and reported as wrong_password.
    let (status, bad) = post_json(
        &app.http,
        &format!("{}/api/setup/connect", app.base),
        &json!({"host": format!("127.0.0.1:{}", fake.port), "password": "nope", "intervalMs": 250}),
    )
    .await;
    assert_eq!(status, 422);
    assert_eq!(bad["errorCode"], "wrong_password");
    assert_eq!(get_json(&app.http, &format!("{}/api/info", app.base)).await["configured"], false);

    // Correct password: saved, verified and returns model + first sample.
    let (status, ok) = post_json(
        &app.http,
        &format!("{}/api/setup/connect", app.base),
        &json!({"host": format!("127.0.0.1:{}", fake.port), "password": PASSWORD, "intervalMs": 250}),
    )
    .await;
    assert_eq!(status, 200, "connect failed: {ok}");
    assert_eq!(ok["ok"], true);
    assert_eq!(ok["protocol"], "scram-sha256");
    assert_eq!(ok["device"]["deviceName"], "HUAWEI N5368X");
    assert_eq!(ok["sample"]["nr"]["rsrp"], -98.0);
    assert!(app.dir.join("config.json").exists());
    let info = get_json(&app.http, &format!("{}/api/info", app.base)).await;
    assert_eq!(info["configured"], true);

    // Poller logs in, samples continuously and enriches live state.
    let live = wait_for(|| async {
        let live = get_json(&app.http, &format!("{}/api/live", app.base)).await;
        if live["state"]["ok"] == true && live["history"].as_array().map(|h| h.len() >= 2).unwrap_or(false) {
            Some(live)
        } else {
            None
        }
    })
    .await;
    assert_eq!(live["state"]["configured"], true);
    assert_eq!(live["state"]["protocol"], "scram-sha256");
    assert_eq!(live["state"]["device"]["softwareVersion"], "10.0.5.2(H1SP9C43)");
    assert_eq!(live["state"]["traffic"]["downloadRate"], 27_546_897u64);
    assert_eq!(live["state"]["month"]["monthDownload"], 101_661_572_905u64);
    assert_eq!(live["state"]["status"]["connectionStatus"], "901");
    assert_eq!(live["sample"]["lte"]["band"], 3);
    assert_eq!(live["sample"]["nr"]["band"], "n78");

    // SSE endpoint answers with an event stream.
    let resp = app
        .http
        .get(format!("{}/api/stream", app.base))
        .send()
        .await
        .unwrap();
    assert_eq!(resp.status(), 200);
    assert!(resp
        .headers()
        .get("content-type")
        .unwrap()
        .to_str()
        .unwrap()
        .starts_with("text/event-stream"));

    // Places CRUD + persistence.
    assert_eq!(get_json(&app.http, &format!("{}/api/places", app.base)).await["places"], json!([]));
    let (status, added) = post_json(
        &app.http,
        &format!("{}/api/places", app.base),
        &json!({"name": "  پشت‌بوم  ", "nrBest": -95.5, "score": 72, "bestAngle": 135}),
    )
    .await;
    assert_eq!(status, 200);
    assert_eq!(added["places"][0]["name"], "پشت‌بوم");
    let id = added["places"][0]["id"].as_str().unwrap().to_string();
    assert!(app.dir.join("places.json").exists());

    let (status, bad) = post_json(&app.http, &format!("{}/api/places", app.base), &json!({"name": "  "})).await;
    assert_eq!(status, 400);
    assert_eq!(bad["ok"], false);

    let (status, deleted) = post_json(
        &app.http,
        &format!("{}/api/places/delete", app.base),
        &json!({"id": id}),
    )
    .await;
    assert_eq!(status, 200);
    assert_eq!(deleted["places"], json!([]));

    // Landing page and embedded assets are served.
    let html = app.http.get(&app.base).send().await.unwrap().bytes().await.unwrap();
    let html = String::from_utf8_lossy(&html);
    assert!(html.contains("Signal Finder"));
    let css = app.http.get(format!("{}/static/app.css", app.base)).send().await.unwrap();
    assert_eq!(css.status(), 200);
    assert!(css.headers().get("content-security-policy").is_some());
}

#[tokio::test]
async fn poller_recovers_after_another_client_steals_the_session() {
    let fake = FakeModem::start(Mode::Scram).await;
    let app = spawn_app().await;
    let (status, ok) = post_json(
        &app.http,
        &format!("{}/api/setup/connect", app.base),
        &json!({"host": format!("127.0.0.1:{}", fake.port), "password": PASSWORD, "intervalMs": 250}),
    )
    .await;
    assert_eq!(status, 200, "connect failed: {ok}");

    let first = wait_for(|| async {
        let live = get_json(&app.http, &format!("{}/api/live", app.base)).await;
        if live["state"]["ok"] == true {
            Some(live["state"]["count"].clone())
        } else {
            None
        }
    })
    .await;
    let logins_before = fake.state.logins.load(std::sync::atomic::Ordering::SeqCst);

    // Simulate LTE H-Monitor / modem web UI logging in.
    fake.steal_session();

    let recovered = wait_for(|| async {
        let live = get_json(&app.http, &format!("{}/api/live", app.base)).await;
        let count = live["state"]["count"].as_u64().unwrap_or(0);
        if live["state"]["ok"] == true && count >= first.as_u64().unwrap_or(0) + 2 {
            Some(json!({"ok": true, "contention": live["state"]["contention"], "okRate": live["state"]["okRate"]}))
        } else {
            None
        }
    })
    .await;
    assert_eq!(recovered["ok"], true);
    let logins_after = fake.state.logins.load(std::sync::atomic::Ordering::SeqCst);
    assert!(logins_after > logins_before, "poller should have re-logged in");
}
