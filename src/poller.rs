//! Background poller: keeps one keep-alive session to the modem, samples the
//! signal at the configured interval and fans updates out to SSE clients.

use std::sync::Arc;
use std::time::{Duration, Instant};

use crate::config::Config;
use crate::modem::client::{ModemClient, ModemError};
use crate::modem::parser::{
    parse_device_info, parse_month_stats, parse_net_status, parse_signal, parse_traffic,
};
use crate::state::{AppState, PollUpdate};

#[derive(Default)]
struct Caches {
    status: Option<(String, Instant)>,
    info_at: Option<Instant>,
    traffic_at: Option<Instant>,
    month_at: Option<Instant>,
}

impl Caches {
    fn reset(&mut self) {
        self.status = None;
        self.info_at = None;
        self.traffic_at = None;
        self.month_at = None;
    }
}

fn is_fatal(code: &str) -> bool {
    matches!(
        code,
        "wrong_password" | "locked_out" | "not_huawei" | "unsupported_endpoint" | "protocol"
    )
}

fn is_session(e: &ModemError) -> bool {
    e.code == "session_expired"
}

async fn fetch_sample(
    cl: &mut ModemClient,
    caches: &mut Caches,
    interval_ms: u64,
) -> Result<PollUpdate, ModemError> {
    // /api/device/signal is the only endpoint polled every tick.
    let signal_xml = cl.get_xml("api/device/signal").await?;
    let latency_ms = cl.last_latency_ms;

    // /api/monitoring/status changes slowly; refresh every 5s (or first time).
    let mut status_updated = false;
    let need_status = caches
        .status
        .as_ref()
        .map(|(_, t)| t.elapsed() > Duration::from_secs(5))
        .unwrap_or(true);
    if need_status {
        match cl.get_xml("api/monitoring/status").await {
            Ok(xml) => {
                caches.status = Some((xml, Instant::now()));
                status_updated = true;
            }
            Err(e) if is_session(&e) => return Err(e),
            Err(_) => {
                // Keep the previous status snapshot if this firmware lacks the endpoint.
            }
        }
    }
    let status_xml = caches.status.as_ref().map(|(x, _)| x.as_str()).unwrap_or("");
    let sample = parse_signal(&signal_xml, status_xml);

    // Device information: once at login, then every 5 minutes.
    let mut device = None;
    let need_info = caches
        .info_at
        .map(|t| t.elapsed() > Duration::from_secs(300))
        .unwrap_or(true);
    if need_info {
        match cl.get_xml("api/device/information").await {
            Ok(xml) => {
                device = Some(parse_device_info(&xml));
                caches.info_at = Some(Instant::now());
            }
            Err(e) if is_session(&e) => return Err(e),
            Err(_) => caches.info_at = Some(Instant::now()),
        }
    }

    // Traffic statistics: every 2 seconds, non-fatal if unsupported.
    let mut traffic = None;
    let need_traffic = caches
        .traffic_at
        .map(|t| t.elapsed() > Duration::from_secs(2))
        .unwrap_or(true);
    if need_traffic {
        match cl.get_xml("api/monitoring/traffic-statistics").await {
            Ok(xml) => {
                traffic = Some(parse_traffic(&xml));
                caches.traffic_at = Some(Instant::now());
            }
            Err(e) if is_session(&e) => return Err(e),
            Err(_) => caches.traffic_at = Some(Instant::now()),
        }
    }

    // Monthly quota: every 60 seconds, non-fatal if unsupported.
    let mut month = None;
    let need_month = caches
        .month_at
        .map(|t| t.elapsed() > Duration::from_secs(60))
        .unwrap_or(true);
    if need_month {
        match cl.get_xml("api/monitoring/month_statistics").await {
            Ok(xml) => {
                month = Some(parse_month_stats(&xml));
                caches.month_at = Some(Instant::now());
            }
            Err(e) if is_session(&e) => return Err(e),
            Err(_) => caches.month_at = Some(Instant::now()),
        }
    }

    let status = if status_updated {
        Some(parse_net_status(status_xml))
    } else {
        None
    };

    Ok(PollUpdate {
        sample,
        latency_ms,
        interval_ms,
        device,
        status,
        traffic,
        month,
    })
}

async fn wait_or_wake(state: &AppState, dur: Duration) {
    let _ = tokio::time::timeout(dur, state.wake.notified()).await;
}

pub async fn run_poller(state: Arc<AppState>) {
    let mut active_gen = u64::MAX;
    let mut cfg = Config::default();
    let mut client: Option<ModemClient> = None;
    let mut caches = Caches::default();
    let mut logged_in = false;
    let mut login_fails: u32 = 0;
    let mut fatal = false;

    loop {
        let cur_gen = state.generation();
        if cur_gen != active_gen {
            active_gen = cur_gen;
            cfg = state.config_snapshot();
            caches.reset();
            login_fails = 0;
            fatal = false;
            logged_in = false;
            client = None;
            if cfg.is_configured() {
                client = Some(ModemClient::new(
                    &cfg.modem.host,
                    cfg.modem.port,
                    &cfg.modem.username,
                    Duration::from_secs(4),
                ));
                state.begin_generation(&cfg);
            } else {
                state.set_unconfigured();
                wait_or_wake(&state, Duration::from_millis(600)).await;
                continue;
            }
        }

        let Some(cl) = client.as_mut() else {
            wait_or_wake(&state, Duration::from_millis(600)).await;
            continue;
        };

        let interval_ms = cfg.interval_ms();
        if fatal {
            // Wrong password / unsupported modem: do not keep hammering the
            // device (HiLink locks accounts after repeated attempts). Wait for
            // new settings from the setup wizard.
            wait_or_wake(&state, Duration::from_millis(600)).await;
            continue;
        }

        let tick_start = Instant::now();

        if !logged_in {
            match cl.login(&cfg.modem.password).await {
                Ok(()) => {
                    logged_in = true;
                    login_fails = 0;
                    caches.reset();
                    if let Some(p) = cl.protocol {
                        state.set_protocol(p);
                    }
                }
                Err(e) => {
                    if is_fatal(&e.code) {
                        fatal = true;
                        logged_in = false;
                        state.record_failure(&e, cl.last_latency_ms, interval_ms, false);
                    } else {
                        login_fails = login_fails.saturating_add(1);
                        let contention = e.code == "rate_limited" || e.code == "session_expired";
                        state.record_failure(&e, cl.last_latency_ms, interval_ms, contention);
                        let backoff = Duration::from_millis((500 + 700 * login_fails as u64).min(5000));
                        wait_or_wake(&state, backoff).await;
                    }
                    continue;
                }
            }
        }

        match fetch_sample(cl, &mut caches, interval_ms).await {
            Ok(update) => {
                login_fails = 0;
                state.push_poll(update);
            }
            Err(e) => {
                if is_fatal(&e.code) {
                    fatal = true;
                    logged_in = false;
                    state.record_failure(&e, cl.last_latency_ms, interval_ms, false);
                    continue;
                }
                if is_session(&e) {
                    // Another client (modem web UI, LTE H-Monitor, another tab)
                    // took the single allowed session. Recover with a fresh one.
                    logged_in = false;
                    cl.reset();
                    state.record_failure(&e, cl.last_latency_ms, interval_ms, true);
                    tokio::time::sleep(Duration::from_millis(80)).await;
                    continue;
                }
                if e.code == "protocol" {
                    logged_in = false;
                }
                state.record_failure(&e, cl.last_latency_ms, interval_ms, false);
                tokio::time::sleep(Duration::from_millis(120)).await;
            }
        }

        let interval = Duration::from_millis(interval_ms);
        let elapsed = tick_start.elapsed();
        if elapsed < interval {
            wait_or_wake(&state, interval - elapsed).await;
        }
    }
}
