mod common;

use std::time::Duration;

use common::{FakeModem, Mode, PASSWORD};
use signal_finder::modem::client::{probe_with, build_http_client, ModemClient};
use signal_finder::modem::parser::parse_signal;

fn client(fake: &FakeModem) -> ModemClient {
    ModemClient::new("127.0.0.1", fake.port, "admin", Duration::from_secs(3))
}

#[tokio::test]
async fn scram_login_and_get_signal() {
    let fake = FakeModem::start(Mode::Scram).await;
    let mut c = client(&fake);
    c.login(PASSWORD).await.unwrap();
    assert_eq!(c.protocol, Some("scram-sha256"));
    let signal = c.get_xml("api/device/signal").await.unwrap();
    let status = c.get_xml("api/monitoring/status").await.unwrap();
    let sample = parse_signal(&signal, &status);
    assert_eq!(sample.nr.rsrp, Some(-98.0));
    assert_eq!(sample.lte.pci, Some(495));
    assert!(sample.endc);
    assert_eq!(fake.state.logins.load(std::sync::atomic::Ordering::SeqCst), 1);
}

#[tokio::test]
async fn wrong_password_is_not_retried() {
    let fake = FakeModem::start(Mode::Scram).await;
    let mut c = client(&fake);
    let err = c.login("wrong-password").await.unwrap_err();
    assert_eq!(err.code, "wrong_password");
    assert_eq!(err.api_code.as_deref(), Some("108006"));
    // Only the SCRAM challenge was attempted; no fallback to legacy endpoints.
    assert_eq!(fake.state.logins.load(std::sync::atomic::Ordering::SeqCst), 0);
}

#[tokio::test]
async fn falls_back_to_legacy_sha256_login() {
    let fake = FakeModem::start(Mode::LegacySha256).await;
    let mut c = client(&fake);
    c.login(PASSWORD).await.unwrap();
    assert_eq!(c.protocol, Some("legacy-sha256"));
    let signal = c.get_xml("api/device/signal").await.unwrap();
    assert!(signal.contains("-98dBm"));
}

#[tokio::test]
async fn falls_back_to_legacy_plain_login() {
    let fake = FakeModem::start(Mode::LegacyPlain).await;
    let mut c = client(&fake);
    c.login(PASSWORD).await.unwrap();
    assert_eq!(c.protocol, Some("legacy-base64"));
    let signal = c.get_xml("api/device/signal").await.unwrap();
    assert!(signal.contains("-98dBm"));
}

#[tokio::test]
async fn reports_protocol_error_when_no_login_method_works() {
    let fake = FakeModem::start(Mode::None).await;
    let mut c = client(&fake);
    let err = c.login(PASSWORD).await.unwrap_err();
    assert_eq!(err.code, "protocol");
}

#[tokio::test]
async fn stolen_session_recovers_with_fresh_login() {
    let fake = FakeModem::start(Mode::Scram).await;
    let mut c = client(&fake);
    c.login(PASSWORD).await.unwrap();
    c.get_xml("api/device/signal").await.unwrap();

    // Another client (modem web UI / LTE H-Monitor) logs in and takes the session.
    fake.steal_session();
    let err = c.get_xml("api/device/signal").await.unwrap_err();
    assert_eq!(err.code, "session_expired");

    // A fresh login must use a brand-new SessionID, not the stolen one.
    c.login(PASSWORD).await.unwrap();
    c.get_xml("api/device/signal").await.unwrap();
    assert_eq!(fake.state.logins.load(std::sync::atomic::Ordering::SeqCst), 2);
}

#[tokio::test]
async fn probe_detects_huawei_modem() {
    let fake = FakeModem::start(Mode::Scram).await;
    let http = build_http_client(Duration::from_millis(1500));
    let result = probe_with(&http, "127.0.0.1", fake.port).await;
    assert!(result.reachable);
    assert!(result.huawei);
    assert!(result.error.is_none());
}

#[tokio::test]
async fn probe_reports_closed_port() {
    // Bind then drop a listener to obtain a port that is almost certainly closed.
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    drop(listener);
    let http = build_http_client(Duration::from_millis(300));
    let result = probe_with(&http, "127.0.0.1", port).await;
    assert!(!result.reachable);
    assert!(result.error.is_some());
}
