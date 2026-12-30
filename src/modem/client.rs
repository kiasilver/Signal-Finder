//! HTTP client for Huawei HiLink / EMUI local APIs.
//!
//! Supported login flows (tried in order):
//! 1. SCRAM-SHA256 (`user/challenge_login` + `user/authentication_login`) —
//!    used by current HiLink/EMUI firmware such as the 5G CPE Max N5368X.
//! 2. Legacy SHA256 (`user/login`, password_type 4) — older HiLink routers.
//! 3. Legacy plain Base64 (`user/login`, password_type 0) — oldest HiLink sticks.
//!
//! The client is read-only: it only calls login and GET endpoints. It never
//! changes modem settings.

use std::time::{Duration, Instant};

use base64::Engine;
use reqwest::header::{
    HeaderMap, ACCEPT, CONTENT_TYPE, COOKIE, SET_COOKIE, USER_AGENT,
};
use reqwest::{Client, Method};
use serde::Serialize;

use crate::modem::parser::error_code;
use crate::modem::scram;

#[derive(Clone, Debug, Serialize)]
pub struct ModemError {
    /// Stable machine-readable code used by the UI (`wrong_password`, `unreachable`, …).
    pub code: String,
    /// English technical detail (safe to show as secondary text / logs).
    pub message: String,
    /// Raw `<error><code>` returned by the modem, when applicable.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub api_code: Option<String>,
}

impl ModemError {
    pub fn new(code: &str, message: impl Into<String>) -> Self {
        Self {
            code: code.to_string(),
            message: message.into(),
            api_code: None,
        }
    }

    fn api(api_code: &str) -> Self {
        let (code, message) = match api_code {
            "108006" => ("wrong_password", "Incorrect modem admin password."),
            "108007" => (
                "locked_out",
                "Too many failed attempts. The modem has temporarily locked logins; wait a few minutes.",
            ),
            "108003" | "108005" | "108009" | "108010" => (
                "rate_limited",
                "The modem is busy or another login is in progress. Close other modem apps and try again.",
            ),
            "125001" | "125002" | "125003" => (
                "session_expired",
                "The modem session expired or was taken over by another client.",
            ),
            "100001" | "100002" | "100003" | "100004" => (
                "unsupported_endpoint",
                "This endpoint is not supported by the modem firmware.",
            ),
            _ => ("protocol", "The modem rejected the request."),
        };
        Self {
            code: code.to_string(),
            message: format!("{message} (code {api_code})"),
            api_code: Some(api_code.to_string()),
        }
    }
}

impl std::fmt::Display for ModemError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}: {}", self.code, self.message)
    }
}

impl std::error::Error for ModemError {}

#[derive(Debug)]
struct Resp {
    status: u16,
    body: String,
    hdr_token: Option<String>,
    hdr_token_one: Option<String>,
    hdr_token_two: Option<String>,
}

fn header_trimmed(headers: &HeaderMap, name: &str) -> Option<String> {
    headers
        .get(name)
        .and_then(|v| v.to_str().ok())
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
}

fn xml_tag(xml: &str, tag: &str) -> Option<String> {
    let open = format!("<{tag}>");
    let close = format!("</{tag}>");
    let start = xml.find(&open)? + open.len();
    let end_rel = xml[start..].find(&close)?;
    let value = xml[start..start + end_rel].trim();
    if value.is_empty() {
        None
    } else {
        Some(value.to_string())
    }
}

pub fn xml_escape(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&apos;")
}

/// Builds an HTTP client suitable for talking to a local modem: never uses a
/// system HTTP proxy (which would break 192.168.x.x requests on many PCs).
pub fn build_http_client(timeout: Duration) -> Client {
    Client::builder()
        .no_proxy()
        .timeout(timeout)
        .connect_timeout(Duration::from_secs(3).min(timeout))
        .redirect(reqwest::redirect::Policy::none())
        .pool_idle_timeout(Duration::from_secs(45))
        .pool_max_idle_per_host(2)
        .build()
        .expect("failed to build HTTP client")
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProbeResult {
    pub host: String,
    pub port: u16,
    pub url: String,
    pub reachable: bool,
    pub huawei: bool,
    pub latency_ms: f64,
    pub error: Option<String>,
}

/// Checks whether a host answers like a Huawei HiLink/EMUI modem.
pub async fn probe_with(http: &Client, host: &str, port: u16) -> ProbeResult {
    let url = format!("http://{host}:{port}/api/webserver/SesTokInfo");
    let started = Instant::now();
    let mut result = ProbeResult {
        host: host.to_string(),
        port,
        url: format!("http://{host}:{port}"),
        reachable: false,
        huawei: false,
        latency_ms: 0.0,
        error: None,
    };
    match http
        .get(&url)
        .timeout(Duration::from_millis(1100))
        .header(USER_AGENT, concat!("SignalFinder/", env!("CARGO_PKG_VERSION")))
        .send()
        .await
    {
        Ok(resp) => {
            let status = resp.status();
            result.reachable = true;
            result.latency_ms = (started.elapsed().as_secs_f64() * 1000.0 * 10.0).round() / 10.0;
            let body = resp.text().await.unwrap_or_default();
            result.huawei = body.contains("<TokInfo>") && body.contains("<SesInfo>");
            if !result.huawei {
                result.error = Some(format!(
                    "Reachable, but it does not look like a Huawei HiLink modem (HTTP {}).",
                    status.as_u16()
                ));
            }
        }
        Err(e) => {
            result.error = Some(if e.is_timeout() {
                "No response (timeout).".to_string()
            } else {
                "Host is not reachable.".to_string()
            });
        }
    }
    result
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum LegacyMode {
    Sha256,
    Plain,
}

pub struct ModemClient {
    http: Client,
    host: String,
    port: u16,
    username: String,
    sid: Option<String>,
    token: Option<String>,
    tok_one: Option<String>,
    tok_two: Option<String>,
    pub protocol: Option<&'static str>,
    pub last_latency_ms: f64,
}

impl ModemClient {
    pub fn new(host: &str, port: u16, username: &str, timeout: Duration) -> Self {
        Self {
            http: build_http_client(timeout),
            host: host.to_string(),
            port,
            username: if username.trim().is_empty() {
                "admin".to_string()
            } else {
                username.trim().to_string()
            },
            sid: None,
            token: None,
            tok_one: None,
            tok_two: None,
            protocol: None,
            last_latency_ms: 0.0,
        }
    }

    pub fn host(&self) -> &str {
        &self.host
    }

    fn url(&self, path: &str) -> String {
        format!("http://{}:{}/{}", self.host, self.port, path.trim_start_matches('/'))
    }

    /// Forgets session state so the next login starts on a brand-new SessionID.
    /// HiLink firmware allows a single active session, so a fresh session is
    /// required to recover after another client (browser UI, LTE H-Monitor) logs in.
    pub fn reset(&mut self) {
        self.sid = None;
        self.token = None;
        self.tok_one = None;
        self.tok_two = None;
    }

    async fn request(
        &mut self,
        method: Method,
        path: &str,
        body: Option<&str>,
        token: Option<&str>,
    ) -> Result<Resp, ModemError> {
        let url = self.url(path);
        let mut rb = self
            .http
            .request(method, &url)
            .header(ACCEPT, "application/json, text/plain, */*")
            .header("_ResponseSource", "Broswer")
            .header(USER_AGENT, concat!("SignalFinder/", env!("CARGO_PKG_VERSION")));

        if let Some(sid) = &self.sid {
            rb = rb.header(COOKIE, format!("SessionID={sid}"));
        }
        if let Some(tok) = token {
            rb = rb.header("__RequestVerificationToken", tok);
        }
        if let Some(b) = body {
            rb = rb
                .header(CONTENT_TYPE, "application/x-www-form-urlencoded; charset=UTF-8;")
                .body(b.to_string());
        }

        let started = Instant::now();
        let resp = rb.send().await.map_err(|e| {
            if e.is_timeout() {
                ModemError::new("timeout", "The modem did not respond in time.")
            } else if e.is_connect() {
                ModemError::new("unreachable", "Could not connect to the modem.")
            } else {
                ModemError::new("unreachable", format!("Network error while contacting the modem: {e}"))
            }
        })?;
        let status = resp.status().as_u16();
        let headers = resp.headers().clone();
        let bytes = resp.bytes().await.map_err(|e| {
            ModemError::new("unreachable", format!("Connection lost while reading the modem reply: {e}"))
        })?;
        self.last_latency_ms = (started.elapsed().as_secs_f64() * 1000.0 * 10.0).round() / 10.0;

        for value in headers.get_all(SET_COOKIE).iter() {
            if let Ok(v) = value.to_str() {
                for part in v.split(';') {
                    let part = part.trim();
                    if let Some(rest) = part.strip_prefix("SessionID=") {
                        let sid = rest.trim();
                        if !sid.is_empty() {
                            self.sid = Some(sid.to_string());
                        }
                    }
                }
            }
        }

        let body = String::from_utf8_lossy(&bytes).into_owned();
        Ok(Resp {
            status,
            body,
            hdr_token: header_trimmed(&headers, "__requestverificationtoken"),
            hdr_token_one: header_trimmed(&headers, "__requestverificationtokenone"),
            hdr_token_two: header_trimmed(&headers, "__requestverificationtokentwo"),
        })
    }

    /// Fetches a fresh SessionID + TokInfo pair.
    async fn fetch_ses_tok(&mut self) -> Result<(), ModemError> {
        self.reset();
        let r = self
            .request(Method::GET, "api/webserver/SesTokInfo", None, None)
            .await?;
        if r.status == 404 || r.status == 405 {
            return Err(ModemError::new(
                "not_huawei",
                "This device does not expose the Huawei HiLink API.",
            ));
        }
        if !(200..300).contains(&r.status) {
            return Err(ModemError::new(
                "protocol",
                format!("The modem answered HTTP {} for the session endpoint.", r.status),
            ));
        }
        let Some(tok) = xml_tag(&r.body, "TokInfo") else {
            return Err(ModemError::new(
                "not_huawei",
                "The device answered, but it does not look like a Huawei HiLink modem.",
            ));
        };
        // Normally Set-Cookie carries SessionID; some firmware only returns SesInfo.
        if self.sid.is_none() {
            self.sid = xml_tag(&r.body, "SesInfo");
        }
        self.token = Some(tok);
        Ok(())
    }

    /// Primary login flow: SCRAM-SHA256.
    async fn try_scram(&mut self, password: &str) -> Result<(), ModemError> {
        self.fetch_ses_tok().await?;
        let first_nonce = scram::random_nonce();
        let challenge_body = format!(
            "<request><username>{}</username><firstnonce>{}</firstnonce><mode>1</mode></request>",
            xml_escape(&self.username),
            first_nonce
        );

        let mut challenge: Option<Resp> = None;
        let mut last_code: Option<String> = None;
        for attempt in 0..5u32 {
            let tok = self.token.clone();
            let r = self
                .request(
                    Method::POST,
                    "api/user/challenge_login",
                    Some(&challenge_body),
                    tok.as_deref(),
                )
                .await?;

            if r.status == 404 || r.status == 405 {
                return Err(ModemError::new(
                    "unsupported_endpoint",
                    "SCRAM login endpoint not available on this firmware.",
                ));
            }
            if xml_tag(&r.body, "salt").is_some() {
                // The challenge response rotates the verification token.
                if let Some(t) = r.hdr_token.clone().filter(|t| !t.is_empty() && !t.contains('#')) {
                    self.token = Some(t);
                }
                challenge = Some(r);
                break;
            }
            if let Some(code) = error_code(&r.body) {
                // 125002/125003 here usually mean a stale token or a concurrent
                // login; restart on a brand-new session and retry briefly.
                if matches!(code.as_str(), "125001" | "125002" | "125003") && attempt < 4 {
                    last_code = Some(code);
                    tokio::time::sleep(Duration::from_millis(250 + 150 * attempt as u64)).await;
                    self.fetch_ses_tok().await?;
                    continue;
                }
                return Err(ModemError::api(&code));
            }
            if !(200..300).contains(&r.status) {
                return Err(ModemError::new(
                    "protocol",
                    format!("Unexpected HTTP {} during login challenge.", r.status),
                ));
            }
            // 2xx without salt or error: not a HiLink challenge response.
            return Err(ModemError::new(
                "unsupported_endpoint",
                "Firmware returned an unexpected login challenge response.",
            ));
        }

        let Some(ch) = challenge else {
            return Err(ModemError::new(
                "rate_limited",
                format!(
                    "The modem kept rejecting the login challenge (code {}). Close other modem apps and try again.",
                    last_code.unwrap_or_else(|| "unknown".to_string())
                ),
            ));
        };

        let salt = xml_tag(&ch.body, "salt")
            .ok_or_else(|| ModemError::new("protocol", "Login challenge did not include a salt."))?;
        let iterations: u32 = xml_tag(&ch.body, "iterations")
            .and_then(|v| v.parse().ok())
            .unwrap_or(1000)
            .clamp(1, 1_000_000);
        let final_nonce = xml_tag(&ch.body, "servernonce")
            .ok_or_else(|| ModemError::new("protocol", "Login challenge did not include a server nonce."))?;

        let proof = scram::compute_proof(password, &salt, iterations, &first_nonce, &final_nonce)
            .map_err(|e| ModemError::new("protocol", e))?;
        let auth_body = format!(
            "<request><clientproof>{proof}</clientproof><finalnonce>{}</finalnonce></request>",
            xml_escape(&final_nonce)
        );
        let tok = self.token.clone();
        let auth = self
            .request(
                Method::POST,
                "api/user/authentication_login",
                Some(&auth_body),
                tok.as_deref(),
            )
            .await?;

        if let Some(code) = error_code(&auth.body) {
            return Err(ModemError::api(&code));
        }
        if auth.status == 404 || auth.status == 405 {
            return Err(ModemError::new(
                "unsupported_endpoint",
                "SCRAM authentication endpoint not available on this firmware.",
            ));
        }
        if !(200..300).contains(&auth.status) {
            return Err(ModemError::new(
                "protocol",
                format!("The modem rejected the login (HTTP {}).", auth.status),
            ));
        }

        // authentication_login returns two single-use tokens plus a combined
        // "#"-separated header that firmware rejects; only use individual ones.
        self.tok_one = auth.hdr_token_one.clone();
        self.tok_two = auth.hdr_token_two.clone();
        self.token = self
            .tok_one
            .clone()
            .or_else(|| auth.hdr_token.clone().filter(|t| !t.is_empty() && !t.contains('#')))
            .or_else(|| self.token.clone());
        self.protocol = Some("scram-sha256");
        Ok(())
    }

    async fn try_legacy(&mut self, password: &str, mode: LegacyMode) -> Result<(), ModemError> {
        self.fetch_ses_tok().await?;
        let (password_field, password_type) = match mode {
            LegacyMode::Sha256 => {
                let digest_hex = hex::encode(scram::sha256(password.as_bytes()));
                let encoded = base64::engine::general_purpose::STANDARD.encode(digest_hex.as_bytes());
                (encoded, "4")
            }
            LegacyMode::Plain => (
                base64::engine::general_purpose::STANDARD.encode(password.as_bytes()),
                "0",
            ),
        };
        let body = format!(
            "<request><Username>{}</Username><Password>{}</Password><password_type>{}</password_type></request>",
            xml_escape(&self.username),
            password_field,
            password_type
        );
        let tok = self.token.clone();
        let r = self
            .request(Method::POST, "api/user/login", Some(&body), tok.as_deref())
            .await?;

        if r.status == 404 || r.status == 405 {
            return Err(ModemError::new(
                "unsupported_endpoint",
                "Legacy login endpoint is not available on this firmware.",
            ));
        }
        if let Some(code) = error_code(&r.body) {
            return Err(ModemError::api(&code));
        }
        if !(200..300).contains(&r.status) {
            return Err(ModemError::new(
                "protocol",
                format!("The modem rejected the legacy login (HTTP {}).", r.status),
            ));
        }
        // A 200 HTML page is the modem's web UI, not an API success reply.
        let trimmed = r.body.trim_start().to_ascii_lowercase();
        if trimmed.starts_with("<!doctype") || trimmed.starts_with("<html") {
            return Err(ModemError::new(
                "unsupported_endpoint",
                "Firmware returned the web UI instead of an API reply.",
            ));
        }

        self.tok_one = r.hdr_token_one.clone();
        self.tok_two = r.hdr_token_two.clone();
        self.token = self
            .tok_one
            .clone()
            .or_else(|| r.hdr_token.clone().filter(|t| !t.is_empty() && !t.contains('#')))
            .or_else(|| self.token.clone());
        self.protocol = Some(match mode {
            LegacyMode::Sha256 => "legacy-sha256",
            LegacyMode::Plain => "legacy-base64",
        });
        Ok(())
    }

    /// Logs in using the best protocol supported by the modem.
    pub async fn login(&mut self, password: &str) -> Result<(), ModemError> {
        let first_error = match self.try_scram(password).await {
            Ok(()) => return Ok(()),
            Err(e) => e,
        };
        // Only protocol-level failures trigger fallbacks. Network errors, wrong
        // passwords and lockouts must never be retried across methods.
        if !matches!(first_error.code.as_str(), "unsupported_endpoint" | "protocol") {
            return Err(first_error);
        }

        let mut last_error = first_error;
        for mode in [LegacyMode::Sha256, LegacyMode::Plain] {
            match self.try_legacy(password, mode).await {
                Ok(()) => return Ok(()),
                Err(e) => {
                    // "Wrong password" on the SHA256 legacy scheme may simply mean
                    // this old firmware expects plain Base64, so try that variant
                    // once. On SCRAM modems a wrong password never reaches here.
                    let retry_other_variant = e.code == "wrong_password" && mode == LegacyMode::Sha256;
                    if !retry_other_variant
                        && !matches!(e.code.as_str(), "unsupported_endpoint" | "protocol")
                    {
                        return Err(e);
                    }
                    last_error = e;
                }
            }
        }
        if last_error.code == "wrong_password" {
            return Err(last_error);
        }
        Err(ModemError::new(
            "protocol",
            format!(
                "This Huawei modem did not accept any supported login method. {}",
                last_error.message
            ),
        ))
    }

    /// Performs an authenticated GET and returns the raw XML body.
    pub async fn get_xml(&mut self, path: &str) -> Result<String, ModemError> {
        let tok = self.token.clone();
        let r = self
            .request(Method::GET, path, None, tok.as_deref())
            .await?;
        if let Some(t) = r.hdr_token.clone().filter(|t| !t.is_empty() && !t.contains('#')) {
            self.token = Some(t);
        }
        if let Some(code) = error_code(&r.body) {
            return Err(ModemError::api(&code));
        }
        if r.status == 404 || r.status == 405 {
            return Err(ModemError::new(
                "unsupported_endpoint",
                format!("Endpoint /{path} is not supported by this modem."),
            ));
        }
        if !(200..300).contains(&r.status) {
            return Err(ModemError::new(
                "http",
                format!("The modem returned HTTP {} for /{path}.", r.status),
            ));
        }
        Ok(r.body)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn xml_tag_extracts_values() {
        assert_eq!(xml_tag("<a><TokInfo>abc</TokInfo></a>", "TokInfo").as_deref(), Some("abc"));
        assert_eq!(xml_tag("<a><salt>  </salt></a>", "salt"), None);
        assert_eq!(xml_tag("<a/>", "TokInfo"), None);
    }

    #[test]
    fn api_errors_map_to_stable_codes() {
        assert_eq!(ModemError::api("108006").code, "wrong_password");
        assert_eq!(ModemError::api("108007").code, "locked_out");
        assert_eq!(ModemError::api("125002").code, "session_expired");
        assert_eq!(ModemError::api("100003").code, "unsupported_endpoint");
        assert_eq!(ModemError::api("999999").code, "protocol");
    }

    #[test]
    fn xml_escape_is_safe() {
        assert_eq!(xml_escape("a<b>&\"'"), "a&lt;b&gt;&amp;&quot;&apos;");
    }
}
