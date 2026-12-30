//! Shared application state: configuration, rolling history, live status,
//! saved places and SSE fan-out.

use std::collections::VecDeque;
use std::fs;
use std::io;
use std::net::{IpAddr, Ipv4Addr};
use std::path::PathBuf;
use std::sync::atomic::{AtomicI64, AtomicU64, Ordering};
use std::sync::{Mutex, RwLock};

use serde_json::json;
use tokio::sync::{broadcast, Notify};

use crate::config::{load_config, save_config, Config, DEFAULT_INTERVAL_MS};
use crate::modem::client::ModemError;
use crate::model::{
    now_ms, DeviceInfo, LiveState, MonthStats, NetStatus, Place, Sample, ServerEvent, Traffic,
};

pub const HISTORY_CAP: usize = 14_400;
pub const OUTCOMES_CAP: usize = 60;
pub const MAX_PLACES: usize = 300;

#[derive(Clone, Debug)]
pub struct AppArgs {
    pub data_dir: PathBuf,
    pub bind: String,
    pub port: u16,
    pub open_browser: bool,
    pub allow_remote_setup: bool,
    pub local_ips: Vec<Ipv4Addr>,
    pub primary_ip: Option<Ipv4Addr>,
}

pub struct PollUpdate {
    pub sample: Sample,
    pub latency_ms: f64,
    pub interval_ms: u64,
    pub device: Option<DeviceInfo>,
    pub status: Option<NetStatus>,
    pub traffic: Option<Traffic>,
    pub month: Option<MonthStats>,
}

pub struct AppState {
    pub args: AppArgs,
    config: RwLock<Config>,
    generation: AtomicU64,
    history: Mutex<VecDeque<Sample>>,
    live: Mutex<LiveState>,
    outcomes: Mutex<VecDeque<bool>>,
    events: broadcast::Sender<ServerEvent>,
    places: Mutex<Vec<Place>>,
    places_path: PathBuf,
    last_contention_ms: AtomicI64,
    place_counter: AtomicU64,
    pub wake: Notify,
}

impl AppState {
    pub fn new(args: AppArgs) -> Self {
        let config = load_config(&args.data_dir).unwrap_or_default();
        let places_path = args.data_dir.join("places.json");
        let places = load_places(&places_path);
        let (events, _) = broadcast::channel(128);
        let live = LiveState {
            configured: config.is_configured(),
            interval_ms: config.interval_ms(),
            modem_host: if config.is_configured() {
                Some(config.modem_label())
            } else {
                None
            },
            server_ts: now_ms(),
            ..Default::default()
        };
        Self {
            args,
            config: RwLock::new(config),
            generation: AtomicU64::new(0),
            history: Mutex::new(VecDeque::with_capacity(HISTORY_CAP)),
            live: Mutex::new(live),
            outcomes: Mutex::new(VecDeque::with_capacity(OUTCOMES_CAP)),
            events,
            places: Mutex::new(places),
            places_path,
            last_contention_ms: AtomicI64::new(0),
            place_counter: AtomicU64::new(0),
            wake: Notify::new(),
        }
    }

    pub fn config_snapshot(&self) -> Config {
        self.config.read().unwrap_or_else(|e| e.into_inner()).clone()
    }

    pub fn generation(&self) -> u64 {
        self.generation.load(Ordering::SeqCst)
    }

    pub fn configured(&self) -> bool {
        self.config_snapshot().is_configured()
    }

    pub fn subscribe(&self) -> broadcast::Receiver<ServerEvent> {
        self.events.subscribe()
    }

    /// Saves a validated configuration and asks the poller to reconnect.
    pub fn apply_config(&self, cfg: Config) -> io::Result<()> {
        save_config(&self.args.data_dir, &cfg)?;
        {
            let mut c = self.config.write().unwrap_or_else(|e| e.into_inner());
            *c = cfg.clone();
        }
        {
            let mut l = self.live.lock().unwrap_or_else(|e| e.into_inner());
            l.configured = true;
            l.connecting = true;
            l.ok = false;
            l.error = None;
            l.error_code = None;
            l.interval_ms = cfg.interval_ms();
            l.modem_host = Some(cfg.modem_label());
        }
        self.generation.fetch_add(1, Ordering::SeqCst);
        self.wake.notify_waiters();
        self.broadcast_state();
        Ok(())
    }

    /// Called by the poller when it notices a new configuration generation.
    pub fn begin_generation(&self, cfg: &Config) {
        self.history.lock().unwrap_or_else(|e| e.into_inner()).clear();
        self.outcomes.lock().unwrap_or_else(|e| e.into_inner()).clear();
        self.last_contention_ms.store(0, Ordering::SeqCst);
        {
            let mut l = self.live.lock().unwrap_or_else(|e| e.into_inner());
            *l = LiveState {
                configured: true,
                connecting: true,
                interval_ms: cfg.interval_ms(),
                modem_host: Some(cfg.modem_label()),
                server_ts: now_ms(),
                ..Default::default()
            };
        }
        self.broadcast_state();
    }

    pub fn set_unconfigured(&self) {
        self.history.lock().unwrap_or_else(|e| e.into_inner()).clear();
        self.outcomes.lock().unwrap_or_else(|e| e.into_inner()).clear();
        {
            let mut l = self.live.lock().unwrap_or_else(|e| e.into_inner());
            *l = LiveState {
                interval_ms: DEFAULT_INTERVAL_MS,
                server_ts: now_ms(),
                ..Default::default()
            };
        }
        self.broadcast_state();
    }

    pub fn set_connecting(&self, connecting: bool) {
        let changed = {
            let mut l = self.live.lock().unwrap_or_else(|e| e.into_inner());
            let changed = l.connecting != connecting;
            l.connecting = connecting;
            changed
        };
        if changed {
            self.broadcast_state();
        }
    }

    pub fn set_protocol(&self, protocol: &str) {
        let mut l = self.live.lock().unwrap_or_else(|e| e.into_inner());
        l.protocol = Some(protocol.to_string());
    }

    pub fn push_poll(&self, update: PollUpdate) {
        {
            let mut hist = self.history.lock().unwrap_or_else(|e| e.into_inner());
            if hist.len() >= HISTORY_CAP {
                let drop_n = hist.len() - HISTORY_CAP + 1;
                hist.drain(..drop_n);
            }
            hist.push_back(update.sample.clone());
        }
        {
            let mut outs = self.outcomes.lock().unwrap_or_else(|e| e.into_inner());
            if outs.len() >= OUTCOMES_CAP {
                outs.pop_front();
            }
            outs.push_back(true);
        }
        {
            let mut l = self.live.lock().unwrap_or_else(|e| e.into_inner());
            l.configured = true;
            l.ok = true;
            l.connecting = false;
            l.count = l.count.saturating_add(1);
            l.error = None;
            l.error_code = None;
            l.latency_ms = update.latency_ms;
            l.interval_ms = update.interval_ms;
            l.last_ok_ts = Some(update.sample.ts);
            if update.device.is_some() {
                l.device = update.device;
            }
            if update.status.is_some() {
                l.status = update.status;
            }
            if update.traffic.is_some() {
                l.traffic = update.traffic;
            }
            if update.month.is_some() {
                l.month = update.month;
            }
        }
        let state = self.snapshot_live();
        let _ = self.events.send(ServerEvent::Sample {
            sample: update.sample,
            state,
        });
    }

    pub fn record_failure(
        &self,
        err: &ModemError,
        latency_ms: f64,
        interval_ms: u64,
        contention_event: bool,
    ) {
        {
            let mut outs = self.outcomes.lock().unwrap_or_else(|e| e.into_inner());
            if outs.len() >= OUTCOMES_CAP {
                outs.pop_front();
            }
            outs.push_back(false);
        }
        if contention_event {
            self.last_contention_ms.store(now_ms(), Ordering::SeqCst);
        }
        {
            let mut l = self.live.lock().unwrap_or_else(|e| e.into_inner());
            l.ok = false;
            l.connecting = false;
            l.error = Some(err.message.clone());
            l.error_code = Some(err.code.clone());
            l.latency_ms = latency_ms;
            l.interval_ms = interval_ms;
        }
        self.broadcast_state();
    }

    pub fn snapshot_live(&self) -> LiveState {
        let mut l = self.live.lock().unwrap_or_else(|e| e.into_inner()).clone();
        let now = now_ms();
        l.server_ts = now;
        let outs = self.outcomes.lock().unwrap_or_else(|e| e.into_inner());
        let total = outs.len();
        let good = outs.iter().filter(|v| **v).count();
        l.ok_rate = if total > 0 {
            ((good as f64 / total as f64) * 100.0).round() / 100.0
        } else {
            0.0
        };
        let stale_after = (l.interval_ms as i64 * 3 + 1500).max(6000);
        let fresh = l.last_ok_ts.map(|ts| now - ts < stale_after).unwrap_or(false);
        if !fresh && l.ok {
            l.ok = false;
        }
        if !l.configured {
            l.ok = false;
        }
        let since_contention = now - self.last_contention_ms.load(Ordering::SeqCst);
        l.contention = since_contention >= 0 && since_contention < 20_000 && good < total && l.ok_rate < 0.9;
        l
    }

    pub fn broadcast_state(&self) {
        let _ = self.events.send(ServerEvent::State {
            state: self.snapshot_live(),
        });
    }

    pub fn history_tail(&self, limit: usize) -> Vec<Sample> {
        let hist = self.history.lock().unwrap_or_else(|e| e.into_inner());
        let skip = hist.len().saturating_sub(limit);
        hist.iter().skip(skip).cloned().collect()
    }

    pub fn history_len(&self) -> usize {
        self.history.lock().unwrap_or_else(|e| e.into_inner()).len()
    }

    // ---------------- places ----------------

    pub fn places(&self) -> Vec<Place> {
        self.places.lock().unwrap_or_else(|e| e.into_inner()).clone()
    }

    pub fn add_place(&self, input: Place) -> Result<Vec<Place>, String> {
        let name: String = input.name.trim().chars().take(80).collect();
        if name.is_empty() {
            return Err("Place name is required.".to_string());
        }
        let ts = now_ms();
        let n = self.place_counter.fetch_add(1, Ordering::SeqCst) + 1;
        let clean_num = |v: Option<f64>| v.filter(|x| x.is_finite());
        let place = Place {
            id: format!("p{ts}-{n}"),
            name,
            ts,
            nr_best: clean_num(input.nr_best),
            nr_avg: clean_num(input.nr_avg),
            nr_sinr: clean_num(input.nr_sinr),
            lte_rsrp: clean_num(input.lte_rsrp),
            score: input.score.filter(|s| (0..=100).contains(s)),
            best_angle: clean_num(input.best_angle).map(|a| ((a % 360.0) + 360.0) % 360.0),
            nr_band: input.nr_band.map(|b| b.chars().take(16).collect()),
            lte_band: clean_num(input.lte_band),
        };
        let mut places = self.places.lock().unwrap_or_else(|e| e.into_inner());
        if places.len() >= MAX_PLACES {
            return Err(format!(
                "Place limit reached ({MAX_PLACES}). Delete old places first."
            ));
        }
        places.push(place);
        save_places(&self.places_path, &places);
        Ok(places.clone())
    }

    pub fn delete_place(&self, id: &str) -> Vec<Place> {
        let mut places = self.places.lock().unwrap_or_else(|e| e.into_inner());
        places.retain(|p| p.id != id);
        save_places(&self.places_path, &places);
        places.clone()
    }

    /// Setup/config changes are only accepted from this computer (loopback or
    /// one of its own LAN addresses) unless the operator passed
    /// `--allow-remote-setup`.
    pub fn client_is_local(&self, addr: IpAddr) -> bool {
        if self.args.allow_remote_setup || addr.is_loopback() {
            return true;
        }
        match addr {
            IpAddr::V4(v4) => self.args.local_ips.contains(&v4),
            IpAddr::V6(v6) => v6.to_ipv4_mapped().map(|v4| self.args.local_ips.contains(&v4)).unwrap_or(false),
        }
    }
}

fn load_places(path: &PathBuf) -> Vec<Place> {
    let Ok(raw) = fs::read_to_string(path) else {
        return Vec::new();
    };
    let mut list: Vec<Place> = serde_json::from_str(&raw).unwrap_or_default();
    list.truncate(MAX_PLACES);
    list
}

fn save_places(path: &PathBuf, places: &[Place]) {
    if let Some(parent) = path.parent() {
        let _ = fs::create_dir_all(parent);
    }
    let json = serde_json::to_vec_pretty(places).unwrap_or_else(|_| json!([]).to_string().into_bytes());
    let tmp = path.with_extension("json.tmp");
    if fs::write(&tmp, &json).is_ok() {
        if fs::rename(&tmp, path).is_err() {
            let _ = fs::remove_file(&tmp);
        }
    }
}
