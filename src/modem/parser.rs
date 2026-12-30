//! Tolerant parsers for Huawei HiLink / EMUI XML responses.
//!
//! Firmware versions differ in tag names, units and which fields they expose,
//! so every lookup tries several aliases and every number is extracted from
//! strings such as `-98dBm`, `DL:650000 UL:650000` or plain `-98`.

use std::collections::HashMap;

use crate::model::{DeviceInfo, LteSignal, MonthStats, NetStatus, NrSignal, Sample, Traffic};

type Fields = HashMap<String, String>;

fn fields(xml: &str) -> Fields {
    let mut map = Fields::new();
    let trimmed = xml.trim_start_matches('\u{feff}').trim();
    let Ok(doc) = roxmltree::Document::parse(trimmed) else {
        return map;
    };
    let root = doc.root_element();
    for child in root.children().filter(|n| n.is_element()) {
        let key = child.tag_name().name().to_ascii_lowercase();
        let mut value = String::new();
        for node in child.children() {
            if let Some(t) = node.text() {
                value.push_str(t);
            }
        }
        let value = value.trim().to_string();
        if !value.is_empty() {
            map.insert(key, value);
        }
    }
    map
}

/// Returns the first non-empty value among the candidate tag names.
fn get<'a>(f: &'a Fields, names: &[&str]) -> Option<&'a str> {
    for name in names {
        if let Some(v) = f.get(*name) {
            let v = v.trim();
            if !v.is_empty() && !v.eq_ignore_ascii_case("null") && !v.eq_ignore_ascii_case("na") {
                return Some(v);
            }
        }
    }
    None
}

/// Extracts the first numeric token (integer or decimal, optional sign) from `s`.
pub fn parse_num(s: &str) -> Option<f64> {
    let bytes = s.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        let b = bytes[i];
        let starts_neg = b == b'-'
            && i + 1 < bytes.len()
            && (bytes[i + 1].is_ascii_digit() || bytes[i + 1] == b'.');
        if b.is_ascii_digit() || starts_neg {
            let start = i;
            let mut j = i + 1;
            let mut seen_dot = b == b'.';
            while j < bytes.len() {
                let c = bytes[j];
                if c.is_ascii_digit() {
                    j += 1;
                } else if c == b'.' && !seen_dot {
                    seen_dot = true;
                    j += 1;
                } else {
                    break;
                }
            }
            if let Ok(v) = s[start..j].parse::<f64>() {
                if v.is_finite() {
                    return Some(v);
                }
            }
            i = j;
        } else {
            i += 1;
        }
    }
    None
}

fn num(f: &Fields, names: &[&str]) -> Option<f64> {
    get(f, names).and_then(parse_num)
}

fn int(f: &Fields, names: &[&str]) -> Option<i64> {
    num(f, names).map(|v| v.round() as i64)
}

fn text(f: &Fields, names: &[&str]) -> String {
    get(f, names).unwrap_or("").to_string()
}

/// Plausibility filter so placeholder values such as `-999` or `0` are ignored.
fn plausible(v: Option<f64>, lo: f64, hi: f64) -> Option<f64> {
    v.filter(|x| *x >= lo && *x <= hi)
}

/// Parses the DL ARFCN from values like `DL:650000 UL:650000`, `650000` or `DL: 650000`.
pub fn dl_arfcn(s: &str) -> Option<i64> {
    let rel = s.to_ascii_uppercase();
    if let Some(pos) = rel.find("DL:") {
        let rest = &s[pos + 3..];
        return parse_num(rest).map(|v| v.round() as i64);
    }
    parse_num(s).map(|v| v.round() as i64)
}

/// Converts an NR-ARFCN into MHz (3GPP TS 38.104 table 5.4.2.1-1).
pub fn nr_freq_mhz(arfcn: i64) -> Option<f64> {
    if arfcn <= 0 {
        return None;
    }
    let a = arfcn as f64;
    if a < 600_000.0 {
        Some(a * 0.005)
    } else if a < 2_016_667.0 {
        Some(3000.0 + (a - 600_000.0) * 0.015)
    } else if a < 3_279_166.0 {
        Some(24250.08 + (a - 2_016_667.0) * 0.06048)
    } else {
        None
    }
}

/// Best-effort NR band name from a centre frequency in MHz.
/// Ranges overlap (e.g. n1/n66) and firmware does not report the band directly,
/// so the most common deployment band is chosen first.
pub fn nr_band_from_freq(freq: f64) -> Option<&'static str> {
    const BANDS: &[(&str, f64, f64)] = &[
        ("n78", 3300.0, 3800.0),
        ("n79", 4400.0, 5000.0),
        ("n77", 3300.0, 4200.0),
        ("n41", 2496.0, 2690.0),
        ("n38", 2570.0, 2620.0),
        ("n40", 2300.0, 2400.0),
        ("n28", 703.0, 803.0),
        ("n20", 791.0, 862.0),
        ("n8", 880.0, 960.0),
        ("n5", 824.0, 894.0),
        ("n71", 617.0, 698.0),
        ("n1", 1920.0, 2170.0),
        ("n2", 1850.0, 1990.0),
        ("n3", 1710.0, 1880.0),
        ("n7", 2500.0, 2690.0),
        ("n66", 1710.0, 2200.0),
        ("n80", 1710.0, 1785.0),
        ("n81", 880.0, 915.0),
        ("n82", 832.0, 862.0),
        ("n83", 1427.0, 1432.0),
        ("n84", 1432.0, 1517.0),
        ("n257", 24250.0, 27500.0),
        ("n258", 24250.0, 27500.0),
        ("n260", 37000.0, 40000.0),
        ("n261", 27500.0, 28350.0),
    ];
    BANDS
        .iter()
        .find(|(_, lo, hi)| freq >= *lo && freq <= *hi)
        .map(|(name, _, _)| *name)
}

fn normalize_bw(s: &str) -> String {
    let t = s.trim();
    if t.is_empty() {
        return String::new();
    }
    let has_alpha = t.chars().any(|c| c.is_ascii_alphabetic());
    if has_alpha {
        t.to_string()
    } else {
        format!("{t}MHz")
    }
}

/// Parses `No1:254No2:495No3:17` (and comma/space separated variants).
pub fn parse_neighbors(s: &str) -> Vec<i64> {
    let mut out = Vec::new();
    let mut rest = s;
    while let Some(pos) = rest.find(':') {
        let after = &rest[pos + 1..];
        let trimmed = after.trim_start();
        let mut end = 0;
        for (idx, ch) in trimmed.char_indices() {
            if ch.is_ascii_digit() {
                end = idx + ch.len_utf8();
            } else {
                break;
            }
        }
        if end > 0 {
            if let Ok(v) = trimmed[..end].parse::<i64>() {
                if !out.contains(&v) && out.len() < 32 {
                    out.push(v);
                }
            }
            rest = &trimmed[end..];
        } else {
            rest = after;
        }
    }
    out
}

pub fn parse_net_status(xml: &str) -> NetStatus {
    let f = fields(xml);
    NetStatus {
        connection_status: text(&f, &["connectionstatus", "connection_status"]),
        network_type: int(&f, &["currentnetworktype", "networktype"]),
        network_type_ex: int(&f, &["currentnetworktypeex", "networktypeex"]),
        endc_raw: get(&f, &["endcstatus"]).map(|v| v == "1").unwrap_or(false),
        signal_icon_nr: int(&f, &["signaliconnr"]),
        signal_icon: int(&f, &["signalicon", "signalstrength"]),
        sim_status: int(&f, &["simstatus"]),
        service_status: int(&f, &["servicestatus"]),
        roaming: get(&f, &["roamingstatus"]).map(|v| v == "1").unwrap_or(false),
        wifi_users: int(&f, &["currentwifiuser", "currenttotalwifiuser"]),
        max_wifi_users: int(&f, &["totalwifiuser"]),
    }
}

/// Parses `api/device/signal` using `status_xml` (`api/monitoring/status`) for the
/// EN-DC flag. Either document may be empty or missing fields.
pub fn parse_signal(signal_xml: &str, status_xml: &str) -> Sample {
    let f = fields(signal_xml);
    let sf = fields(status_xml);

    let nr_rsrp = plausible(num(&f, &["nrrsrp", "nr_rsrp", "nrrsrpdl"]), -160.0, -20.0);
    let nr_rsrq = plausible(num(&f, &["nrrsrq", "nr_rsrq"]), -40.0, 10.0);
    let nr_sinr = plausible(num(&f, &["nrsinr", "nr_sinr"]), -30.0, 60.0);

    let nre = get(&f, &["nrearfcn", "nr_arfcn", "nrnarfcn"]).and_then(dl_arfcn);
    let mut freq = nre.and_then(nr_freq_mhz);
    if freq.is_none() {
        // Some firmwares only expose the downlink frequency in kHz.
        if let Some(khz) = num(&f, &["nrdlfreq", "nr_dl_freq", "nrfreq"]) {
            if khz > 100_000.0 {
                freq = Some(khz / 1000.0);
            } else if khz > 0.0 {
                freq = Some(khz);
            }
        }
    }
    let band = freq.and_then(nr_band_from_freq).map(|b| b.to_string());
    let nr = NrSignal {
        rsrp: nr_rsrp,
        rsrq: nr_rsrq,
        sinr: nr_sinr,
        arfcn: nre,
        band,
        freq_mhz: freq.map(|v| v.round() as i64),
        bw: normalize_bw(&text(
            &f,
            &["nrdlbandwidth", "nr_dl_bandwidth", "nrbw", "nrdlband"],
        )),
        rank: plausible(num(&f, &["nrrank", "nr_rank"]), 0.0, 16.0),
        cqi: plausible(num(&f, &["nrcqi0", "nrcqi", "nr_cqi"]), 0.0, 15.0),
        bler: plausible(num(&f, &["nrbler", "nr_bler"]), 0.0, 100.0),
        ul_bw: normalize_bw(&text(
            &f,
            &["nrulbandwidth", "nr_ul_bandwidth", "nrulbw"],
        )),
    };

    let lte_pci = int(&f, &["pci", "lte_pci"]).filter(|v| *v >= 0 && *v <= 1007);
    let mut neighbors = parse_neighbors(&text(
        &f,
        &["nei_cellid", "neighbor_cellid", "neighbour_cellid", "neighboring_cell"],
    ));
    if let Some(own) = lte_pci {
        neighbors.retain(|n| *n != own);
    }
    let lte = LteSignal {
        rsrp: plausible(num(&f, &["rsrp", "lte_rsrp", "rsrpdl"]), -160.0, -20.0),
        rsrq: plausible(num(&f, &["rsrq", "lte_rsrq"]), -40.0, 10.0),
        sinr: plausible(num(&f, &["sinr", "lte_sinr"]), -30.0, 60.0),
        rssi: plausible(num(&f, &["rssi", "lte_rssi"]), -130.0, 0.0),
        band: int(&f, &["band", "lte_band"]).filter(|v| *v > 0 && *v < 100),
        earfcn: get(&f, &["earfcn", "lte_earfcn", "earfcndl"]).and_then(dl_arfcn),
        pci: lte_pci,
        enodeb: text(&f, &["enodeb_id", "enodeb", "enbid"]),
        cell_id: text(&f, &["cell_id", "cellid"]),
        tac: text(&f, &["tac"]),
        dl_bw: normalize_bw(&text(&f, &["dlbandwidth", "dl_bandwidth", "lte_dlbandwidth"])),
        tm: text(&f, &["transmode", "transmissionmode"]),
        cqi: plausible(num(&f, &["cqi0", "cqi"]), 0.0, 15.0),
        neighbors,
    };

    // Status is sometimes stale (or absent) even while NR is being measured, so
    // 5G is considered active when either the status flag or live NR data says so.
    let status_endc = get(&sf, &["endcstatus"]).map(|v| v == "1").unwrap_or(false);
    let icon_nr = num(&sf, &["signaliconnr"]).unwrap_or(0.0);
    let endc = status_endc || nr.rsrp.is_some() || icon_nr > 0.0;

    Sample {
        ts: crate::model::now_ms(),
        endc,
        conn: text(&sf, &["connectionstatus", "connection_status"]),
        plmn: text(&f, &["plmn"]),
        nr,
        lte,
    }
}

fn mask_middle(s: &str) -> String {
    let chars: Vec<char> = s.trim().chars().collect();
    let n = chars.len();
    if n == 0 {
        return String::new();
    }
    if n <= 4 {
        return "*".repeat(n);
    }
    if n <= 8 {
        let head: String = chars[..2].iter().collect();
        let tail: String = chars[n - 2..].iter().collect();
        return format!("{head}{}{tail}", "*".repeat(n - 4));
    }
    let head: String = chars[..3].iter().collect();
    let tail: String = chars[n - 4..].iter().collect();
    format!("{head}{}{tail}", "*".repeat(n - 7))
}

pub fn parse_device_info(xml: &str) -> DeviceInfo {
    let f = fields(xml);
    let device_name = text(&f, &["devicename", "device_name", "model", "spreadname_en"]);
    DeviceInfo {
        device_name: if device_name.is_empty() {
            "Huawei modem".to_string()
        } else {
            device_name
        },
        product_family: text(&f, &["productfamily", "product_family"]),
        hardware_version: text(&f, &["hardwareversion", "hardware_version"]),
        software_version: text(&f, &["softwareversion", "software_version"]),
        web_ui_version: text(&f, &["webuiversion", "web_ui_version"]),
        work_mode: text(&f, &["workmode", "work_mode"]),
        support_mode: text(&f, &["supportmode", "support_mode"]),
        classify: text(&f, &["classify"]),
        mccmnc: text(&f, &["mccmnc"]),
        uptime_sec: parse_num(&text(&f, &["uptime"]))
            .filter(|v| *v >= 0.0)
            .map(|v| v as u64),
        imei_masked: mask_middle(&text(&f, &["imei", "imei_number"])),
        serial_masked: mask_middle(&text(&f, &["serialnumber", "serial_number"])),
    }
}

fn as_u64(v: Option<f64>) -> u64 {
    v.filter(|x| x.is_finite() && *x >= 0.0)
        .map(|x| x.min(u64::MAX as f64) as u64)
        .unwrap_or(0)
}

pub fn parse_traffic(xml: &str) -> Traffic {
    let f = fields(xml);
    Traffic {
        download_rate: as_u64(num(&f, &["currentdownloadrate", "current_download_rate"])),
        upload_rate: as_u64(num(&f, &["currentuploadrate", "current_upload_rate"])),
        current_download: as_u64(num(&f, &["currentdownload", "current_download"])),
        current_upload: as_u64(num(&f, &["currentupload", "current_upload"])),
        total_download: as_u64(num(&f, &["totaldownload", "total_download"])),
        total_upload: as_u64(num(&f, &["totalupload", "total_upload"])),
        connect_time_sec: as_u64(num(&f, &["currentconnecttime", "current_connect_time"])),
    }
}

pub fn parse_month_stats(xml: &str) -> MonthStats {
    let f = fields(xml);
    MonthStats {
        month_download: as_u64(num(&f, &["currentmonthdownload"])),
        month_upload: as_u64(num(&f, &["currentmonthupload"])),
        day_used: as_u64(num(&f, &["currentdayused"])),
        month_duration_sec: as_u64(num(&f, &["monthduration"])),
        last_clear: text(&f, &["monthlastcleartime"]),
    }
}

/// Extracts `<error><code>…</code></error>` if present.
pub fn error_code(xml: &str) -> Option<String> {
    let f = fields(xml);
    if f.get("code").is_some() {
        // Only treat the document as an error if it has no regular response root.
        let t = xml.trim_start_matches('\u{feff}').trim_start();
        if t.starts_with("<error") || t.contains("<error>") {
            return f.get("code").cloned();
        }
    }
    if xml.contains("<error>") {
        return f.get("code").cloned().or_else(|| Some("?".to_string()));
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    const SIGNAL_NR: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<response>
<pci>495</pci><cell_id>0092872-013</cell_id><rsrq>-11.0dB</rsrq><rsrp>-92dBm</rsrp>
<rssi>-59dBm</rssi><sinr>2dB</sinr><mode>7</mode><ulbandwidth>20MHz</ulbandwidth>
<dlbandwidth>20MHz</dlbandwidth><earfcn>DL:1500 UL:19500</earfcn><tac>44220</tac><band>3</band>
<nei_cellid>No1:254No2:495No3:17</nei_cellid><plmn>43211</plmn><transmode>TM[4]</transmode>
<enodeb_id>0092872</enodeb_id><cqi0>7</cqi0><cqi1>7</cqi1><nrcqi0>10</nrcqi0><nrcqi1>0</nrcqi1>
<nrdlbandwidth>100MHz</nrdlbandwidth><nrearfcn>DL:650000 UL:650000</nrearfcn>
<nrsinr>11dB</nrsinr><nrrsrp>-98dBm</nrrsrp><nrrsrq>-10.0dB</nrrsrq><nrrank>2</nrrank>
</response>"#;

    const SIGNAL_LTE_ONLY: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<response><pci>253</pci><rsrp>-91dBm</rsrp><sinr>-6dB</sinr><band>40</band>
<earfcn>DL:38950 UL:38950</earfcn><plmn>43211</plmn><nrearfcn></nrearfcn>
<nrrsrp></nrrsrp><nei_cellid></nei_cellid></response>"#;

    const SIGNAL_REAL_MODEM: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<response><pci>126</pci><cell_id>0171332-013</cell_id><rsrq>-8.0dB</rsrq><rsrp>-66dBm</rsrp>
<rssi>-31dBm</rssi><sinr>-2dB</sinr><dlbandwidth>20MHz</dlbandwidth><earfcn>DL:1800 UL:19800</earfcn>
<band>3</band><nei_cellid></nei_cellid><plmn>43235</plmn><transmode>TM[4]</transmode><enodeb_id>0171332</enodeb_id>
<cqi0>8</cqi0><nrcqi0>15</nrcqi0><nrdlbandwidth>100MHz</nrdlbandwidth><nrearfcn>DL:643333 UL:643333</nrearfcn>
<nrdlfreq>3650000kHz</nrdlfreq><nrsinr>24dB</nrsinr><nrrsrp>-60dBm</nrrsrp><nrrsrq>-10.0dB</nrrsrq>
<nrbler>56</nrbler><nrrank>2</nrrank><nrrsrp2>-70dBm</nrrsrp2></response>"#;

    const STATUS_NR: &str = r#"<response><ConnectionStatus>901</ConnectionStatus><EndcStatus>1</EndcStatus>
<SignalIconNr>4</SignalIconNr><CurrentNetworkType>19</CurrentNetworkType><SimStatus>1</SimStatus></response>"#;

    const STATUS_LTE: &str = r#"<response><ConnectionStatus>901</ConnectionStatus><EndcStatus>0</EndcStatus>
<SignalIconNr>0</SignalIconNr><CurrentNetworkType>19</CurrentNetworkType></response>"#;

    #[test]
    fn parse_num_handles_units_and_garbage() {
        assert_eq!(parse_num("-98dBm"), Some(-98.0));
        assert_eq!(parse_num("100MHz"), Some(100.0));
        assert_eq!(parse_num(" -10.5 dB"), Some(-10.5));
        assert_eq!(parse_num("abc"), None);
        assert_eq!(parse_num(""), None);
        assert_eq!(parse_num("null"), None);
    }

    #[test]
    fn arfcn_and_band_mapping() {
        assert_eq!(dl_arfcn("DL:650000 UL:650000"), Some(650000));
        assert_eq!(dl_arfcn("DL:1500 UL:19500"), Some(1500));
        assert_eq!(dl_arfcn("38950"), Some(38950));
        assert_eq!(dl_arfcn(""), None);
        assert_eq!(nr_freq_mhz(650000), Some(3750.0));
        assert_eq!(nr_band_from_freq(3750.0), Some("n78"));
        assert_eq!(nr_band_from_freq(3432.0), Some("n78"));
        assert_eq!(nr_band_from_freq(2601.0), Some("n41"));
        assert_eq!(nr_band_from_freq(3650.0), Some("n78"));
        assert_eq!(nr_band_from_freq(4850.0), Some("n79"));
        assert_eq!(nr_freq_mhz(0), None);
    }

    #[test]
    fn parses_nr_sample() {
        let s = parse_signal(SIGNAL_NR, STATUS_NR);
        assert!(s.endc);
        assert_eq!(s.conn, "901");
        assert_eq!(s.nr.rsrp, Some(-98.0));
        assert_eq!(s.nr.sinr, Some(11.0));
        assert_eq!(s.nr.band.as_deref(), Some("n78"));
        assert_eq!(s.nr.bw, "100MHz");
        assert_eq!(s.nr.rank, Some(2.0));
        assert_eq!(s.nr.arfcn, Some(650000));
        assert_eq!(s.nr.freq_mhz, Some(3750));
        assert_eq!(s.lte.rsrp, Some(-92.0));
        assert_eq!(s.lte.sinr, Some(2.0));
        assert_eq!(s.lte.band, Some(3));
        assert_eq!(s.lte.pci, Some(495));
        assert_eq!(s.lte.enodeb, "0092872");
        assert_eq!(s.lte.earfcn, Some(1500));
        assert_eq!(s.lte.neighbors, vec![254, 17]);
        assert_eq!(s.plmn, "43211");
    }

    #[test]
    fn parses_lte_only() {
        let s = parse_signal(SIGNAL_LTE_ONLY, STATUS_LTE);
        assert!(!s.endc);
        assert_eq!(s.nr.rsrp, None);
        assert_eq!(s.nr.band, None);
        assert_eq!(s.lte.pci, Some(253));
        assert_eq!(s.lte.band, Some(40));
        assert!(s.lte.neighbors.is_empty());
    }

    #[test]
    fn endc_inferred_from_live_nr_when_status_is_stale() {
        let s = parse_signal(SIGNAL_NR, STATUS_LTE);
        assert_eq!(s.nr.rsrp, Some(-98.0));
        assert!(s.endc);
    }

    #[test]
    fn parses_real_n5368x_sample() {
        let s = parse_signal(SIGNAL_REAL_MODEM, STATUS_NR);
        assert!(s.endc);
        assert_eq!(s.nr.rsrp, Some(-60.0));
        assert_eq!(s.nr.sinr, Some(24.0));
        assert_eq!(s.nr.band.as_deref(), Some("n78"));
        assert_eq!(s.nr.freq_mhz, Some(3650));
        assert_eq!(s.nr.rank, Some(2.0));
        assert_eq!(s.nr.cqi, Some(15.0));
        assert_eq!(s.nr.bler, Some(56.0));
        assert_eq!(s.lte.band, Some(3));
        assert_eq!(s.lte.pci, Some(126));
        assert_eq!(s.lte.tm, "TM[4]");
        assert_eq!(s.plmn, "43235");
        assert_eq!(s.nr.rsrq, Some(-10.0));
    }

    #[test]
    fn parses_variant_tags_without_units() {
        let sig = "<response><NrRsrp>-101</NrRsrp><NR_SINR>-3</NR_SINR><nr_arfcn>632628</nr_arfcn>\
                   <nrdlbandwidth>80</nrdlbandwidth><RSRP>-88</RSRP><Band>B1</Band><earfcn>DL: 300</earfcn>\
                   <pci>12</pci><nei_cellid>No1:12, No2:44</nei_cellid></response>";
        let st = "<response><ConnectionStatus>901</ConnectionStatus></response>";
        let s = parse_signal(sig, st);
        assert!(s.endc);
        assert_eq!(s.nr.rsrp, Some(-101.0));
        assert_eq!(s.nr.sinr, Some(-3.0));
        assert_eq!(s.nr.bw, "80MHz");
        assert_eq!(s.nr.band.as_deref(), Some("n78"));
        assert_eq!(s.lte.rsrp, Some(-88.0));
        assert_eq!(s.lte.band, Some(1));
        assert_eq!(s.lte.earfcn, Some(300));
        assert_eq!(s.lte.neighbors, vec![44]);
    }

    #[test]
    fn invalid_and_empty_documents_do_not_panic() {
        let s = parse_signal("", "");
        assert!(!s.endc);
        assert_eq!(s.nr.rsrp, None);
        assert_eq!(s.lte.rsrp, None);
        let s = parse_signal("<not-xml", "<response><EndcStatus>1</EndcStatus></response>");
        assert!(s.endc);
    }

    #[test]
    fn device_info_masks_identifiers() {
        let xml = "<response><DeviceName>HUAWEI N5368X</DeviceName><SerialNumber>ABCDEFGH1234</SerialNumber>\
                   <Imei>864067050696180</Imei><HardwareVersion>WDUCCPR0LNR</HardwareVersion>\
                   <SoftwareVersion>10.0.5.2</SoftwareVersion><WebUIVersion>WEBUI 10.0.5.1</WebUIVersion>\
                   <ProductFamily>LTE</ProductFamily><workmode>LTE</workmode><Mccmnc>43235</Mccmnc>\
                   <uptime>6691</uptime><Classify>cpe</Classify></response>";
        let d = parse_device_info(xml);
        assert_eq!(d.device_name, "HUAWEI N5368X");
        assert_eq!(d.imei_masked, "864********6180");
        assert_eq!(d.serial_masked, "ABC*****1234");
        assert_eq!(d.uptime_sec, Some(6691));
        assert_eq!(d.mccmnc, "43235");
        assert_eq!(d.software_version, "10.0.5.2");
    }

    #[test]
    fn parses_traffic_and_month() {
        let t = parse_traffic("<response><CurrentConnectTime>6638</CurrentConnectTime><CurrentUpload>2083602498</CurrentUpload><CurrentDownload>101661572905</CurrentDownload><CurrentDownloadRate>27546897</CurrentDownloadRate><CurrentUploadRate>385797</CurrentUploadRate><TotalDownload>101661572905</TotalDownload><TotalUpload>2083602498</TotalUpload></response>");
        assert_eq!(t.download_rate, 27_546_897);
        assert_eq!(t.upload_rate, 385_797);
        assert_eq!(t.total_download, 101_661_572_905);
        assert_eq!(t.connect_time_sec, 6638);
        let m = parse_month_stats("<response><CurrentMonthDownload>100</CurrentMonthDownload><CurrentMonthUpload>20</CurrentMonthUpload><CurrentDayUsed>30</CurrentDayUsed><MonthLastClearTime>2026-12-29</MonthLastClearTime></response>");
        assert_eq!(m.month_download, 100);
        assert_eq!(m.month_upload, 20);
        assert_eq!(m.day_used, 30);
        assert_eq!(m.last_clear, "2026-12-29");
    }

    #[test]
    fn detects_error_codes() {
        assert_eq!(error_code("<error><code>125002</code></error>"), Some("125002".into()));
        assert_eq!(error_code("<?xml version=\"1.0\"?>\n<error><code>108006</code><message/></error>"), Some("108006".into()));
        assert_eq!(error_code("<response><x>1</x></response>"), None);
        assert_eq!(error_code("garbage"), None);
    }

    #[test]
    fn net_status_parse() {
        let st = parse_net_status(STATUS_NR);
        assert!(st.endc_raw);
        assert_eq!(st.connection_status, "901");
        assert_eq!(st.signal_icon_nr, Some(4));
        assert_eq!(st.network_type, Some(19));
        assert_eq!(st.sim_status, Some(1));
    }
}
