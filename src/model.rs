//! Serialisable data models shared by the poller, HTTP API and web UI.

use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Serialize, Deserialize, Default, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct NrSignal {
    pub rsrp: Option<f64>,
    pub rsrq: Option<f64>,
    pub sinr: Option<f64>,
    pub arfcn: Option<i64>,
    pub band: Option<String>,
    pub freq_mhz: Option<i64>,
    pub bw: String,
    pub rank: Option<f64>,
    pub cqi: Option<f64>,
    pub bler: Option<f64>,
    pub ul_bw: String,
}

#[derive(Clone, Debug, Serialize, Deserialize, Default, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct LteSignal {
    pub rsrp: Option<f64>,
    pub rsrq: Option<f64>,
    pub sinr: Option<f64>,
    pub rssi: Option<f64>,
    pub band: Option<i64>,
    pub earfcn: Option<i64>,
    pub pci: Option<i64>,
    pub enodeb: String,
    pub cell_id: String,
    pub tac: String,
    pub dl_bw: String,
    pub tm: String,
    pub cqi: Option<f64>,
    pub neighbors: Vec<i64>,
}

#[derive(Clone, Debug, Serialize, Deserialize, Default, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Sample {
    /// Unix epoch in milliseconds.
    pub ts: i64,
    /// True when 5G NR is active (EN-DC or SA), inferred from status and live NR measures.
    pub endc: bool,
    /// Modem ConnectionStatus code (901 = connected on HiLink).
    pub conn: String,
    pub plmn: String,
    pub nr: NrSignal,
    pub lte: LteSignal,
}

#[derive(Clone, Debug, Serialize, Deserialize, Default, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct DeviceInfo {
    pub device_name: String,
    pub product_family: String,
    pub hardware_version: String,
    pub software_version: String,
    pub web_ui_version: String,
    pub work_mode: String,
    pub support_mode: String,
    pub classify: String,
    pub mccmnc: String,
    pub uptime_sec: Option<u64>,
    pub imei_masked: String,
    pub serial_masked: String,
}

#[derive(Clone, Debug, Serialize, Deserialize, Default, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct NetStatus {
    pub connection_status: String,
    pub network_type: Option<i64>,
    pub network_type_ex: Option<i64>,
    pub endc_raw: bool,
    pub signal_icon_nr: Option<i64>,
    pub signal_icon: Option<i64>,
    pub sim_status: Option<i64>,
    pub service_status: Option<i64>,
    pub roaming: bool,
    pub wifi_users: Option<i64>,
    pub max_wifi_users: Option<i64>,
}

#[derive(Clone, Debug, Serialize, Deserialize, Default, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Traffic {
    pub download_rate: u64,
    pub upload_rate: u64,
    pub current_download: u64,
    pub current_upload: u64,
    pub total_download: u64,
    pub total_upload: u64,
    pub connect_time_sec: u64,
}

#[derive(Clone, Debug, Serialize, Deserialize, Default, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct MonthStats {
    pub month_download: u64,
    pub month_upload: u64,
    pub day_used: u64,
    pub month_duration_sec: u64,
    pub last_clear: String,
}

/// Live connection state exposed by `/api/live` and pushed over SSE.
#[derive(Clone, Debug, Serialize, Deserialize, Default, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct LiveState {
    pub configured: bool,
    pub ok: bool,
    pub connecting: bool,
    pub count: u64,
    pub error: Option<String>,
    pub error_code: Option<String>,
    pub contention: bool,
    pub ok_rate: f64,
    pub latency_ms: f64,
    pub interval_ms: u64,
    pub server_ts: i64,
    pub last_ok_ts: Option<i64>,
    pub protocol: Option<String>,
    pub modem_host: Option<String>,
    pub status: Option<NetStatus>,
    pub device: Option<DeviceInfo>,
    pub traffic: Option<Traffic>,
    pub month: Option<MonthStats>,
}

#[derive(Clone, Debug, Serialize, Deserialize, Default, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Place {
    #[serde(default)]
    pub id: String,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub ts: i64,
    #[serde(default)]
    pub nr_best: Option<f64>,
    #[serde(default)]
    pub nr_avg: Option<f64>,
    #[serde(default)]
    pub nr_sinr: Option<f64>,
    #[serde(default)]
    pub lte_rsrp: Option<f64>,
    #[serde(default)]
    pub score: Option<i64>,
    #[serde(default)]
    pub best_angle: Option<f64>,
    #[serde(default)]
    pub nr_band: Option<String>,
    #[serde(default)]
    pub lte_band: Option<f64>,
}

/// Events pushed to browsers over Server-Sent Events.
#[derive(Clone, Debug, Serialize)]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum ServerEvent {
    Sample { sample: Sample, state: LiveState },
    State { state: LiveState },
}

pub fn now_ms() -> i64 {
    use std::time::{SystemTime, UNIX_EPOCH};
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}
