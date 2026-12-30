//! Local network helpers: LAN URLs for phones/tablets and Huawei modem discovery.

use std::collections::HashSet;
use std::net::{IpAddr, Ipv4Addr, UdpSocket};
use std::time::Duration;

use futures_util::future::join_all;

use crate::modem::client::{build_http_client, probe_with, ProbeResult};

/// Best guess of this PC's LAN IPv4 address (no packets are sent: a UDP socket
/// is only `connect`ed so the OS picks the outbound interface).
pub fn primary_local_ipv4() -> Option<Ipv4Addr> {
    for target in ["8.8.8.8:80", "192.168.8.1:80", "1.1.1.1:80"] {
        let Ok(sock) = UdpSocket::bind("0.0.0.0:0") else {
            continue;
        };
        if sock.connect(target).is_err() {
            continue;
        }
        if let Ok(local) = sock.local_addr() {
            if let IpAddr::V4(ip) = local.ip() {
                if !ip.is_loopback() && !ip.is_link_local() && !ip.is_unspecified() {
                    return Some(ip);
                }
            }
        }
    }
    None
}

/// All non-loopback IPv4 addresses of this machine (best effort).
pub fn local_ipv4s() -> Vec<Ipv4Addr> {
    let mut out: Vec<Ipv4Addr> = Vec::new();
    let mut push = |ip: Ipv4Addr| {
        if !ip.is_loopback() && !ip.is_link_local() && !ip.is_unspecified() && !out.contains(&ip) {
            out.push(ip);
        }
    };

    if let Some(ip) = primary_local_ipv4() {
        push(ip);
    }

    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        if let Ok(output) = std::process::Command::new("ipconfig")
            .creation_flags(CREATE_NO_WINDOW)
            .output()
        {
            let text = String::from_utf8_lossy(&output.stdout);
            for line in text.lines() {
                let Some((label, value)) = line.split_once(':') else {
                    continue;
                };
                if !label.to_ascii_lowercase().contains("ipv4") {
                    continue;
                }
                let value = value.trim().split_whitespace().next().unwrap_or("");
                if let Ok(ip) = value.parse::<Ipv4Addr>() {
                    push(ip);
                }
            }
        }
    }
    #[cfg(not(windows))]
    {
        if let Ok(output) = std::process::Command::new("hostname").arg("-I").output() {
            let text = String::from_utf8_lossy(&output.stdout);
            for token in text.split_whitespace() {
                if let Ok(ip) = token.parse::<Ipv4Addr>() {
                    push(ip);
                }
            }
        }
    }
    out
}

/// Default gateways from the OS routing table (Windows `route print`, Linux `ip route`).
pub fn default_gateways() -> Vec<Ipv4Addr> {
    let mut out = Vec::new();

    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        if let Ok(output) = std::process::Command::new("route")
            .args(["print", "-4"])
            .creation_flags(CREATE_NO_WINDOW)
            .output()
        {
            let text = String::from_utf8_lossy(&output.stdout);
            for line in text.lines() {
                let tokens: Vec<&str> = line.split_whitespace().collect();
                if tokens.len() >= 4 && tokens[0] == "0.0.0.0" && tokens[1] == "0.0.0.0" {
                    if let Ok(ip) = tokens[2].parse::<Ipv4Addr>() {
                        if !ip.is_unspecified() && !out.contains(&ip) {
                            out.push(ip);
                        }
                    }
                }
            }
        }
    }
    #[cfg(not(windows))]
    {
        if let Ok(output) = std::process::Command::new("ip").args(["route", "show", "default"]).output() {
            let text = String::from_utf8_lossy(&output.stdout);
            for line in text.lines() {
                let tokens: Vec<&str> = line.split_whitespace().collect();
                if tokens.len() >= 3 && tokens[0] == "default" && tokens[1] == "via" {
                    if let Ok(ip) = tokens[2].parse::<Ipv4Addr>() {
                        if !out.contains(&ip) {
                            out.push(ip);
                        }
                    }
                }
            }
        }
    }
    out
}

/// Ordered, de-duplicated list of addresses likely to host the modem.
/// Gateways of active interfaces come first, then the classic Huawei addresses.
pub fn discovery_candidates(local_ips: &[Ipv4Addr]) -> Vec<String> {
    let mut seen: HashSet<Ipv4Addr> = local_ips.iter().copied().collect();
    let mut out: Vec<String> = Vec::new();
    let mut add = |ip: Ipv4Addr| {
        if !ip.is_unspecified() && !ip.is_loopback() && seen.insert(ip) {
            out.push(ip.to_string());
        }
    };

    for gw in default_gateways() {
        add(gw);
    }
    for ip in local_ips {
        let o = ip.octets();
        add(Ipv4Addr::new(o[0], o[1], o[2], 1));
    }
    for common in [
        Ipv4Addr::new(192, 168, 8, 1),
        Ipv4Addr::new(192, 168, 1, 1),
        Ipv4Addr::new(192, 168, 0, 1),
        Ipv4Addr::new(192, 168, 100, 1),
        Ipv4Addr::new(192, 168, 3, 1),
        Ipv4Addr::new(192, 168, 18, 1),
        Ipv4Addr::new(192, 168, 9, 1),
        Ipv4Addr::new(10, 0, 0, 1),
        Ipv4Addr::new(172, 16, 0, 1),
    ] {
        add(common);
    }
    out.truncate(12);
    out
}

/// Probes candidate addresses in parallel and returns the reachable ones,
/// with Huawei HiLink devices first.
pub async fn discover_modems(local_ips: &[Ipv4Addr]) -> Vec<ProbeResult> {
    let candidates = discovery_candidates(local_ips);
    let http = build_http_client(Duration::from_millis(1200));
    let futures = candidates
        .iter()
        .map(|host| probe_with(&http, host, 80));
    let mut results: Vec<ProbeResult> = join_all(futures)
        .await
        .into_iter()
        .filter(|r| r.reachable)
        .collect();
    results.sort_by(|a, b| {
        b.huawei
            .cmp(&a.huawei)
            .then_with(|| a.latency_ms.partial_cmp(&b.latency_ms).unwrap_or(std::cmp::Ordering::Equal))
    });
    results
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn candidates_include_classic_huawei_addresses() {
        let c = discovery_candidates(&[Ipv4Addr::new(192, 168, 8, 102)]);
        let text = c.join(",");
        assert!(text.contains("192.168.8.1"));
        assert!(text.contains("192.168.1.1"));
        assert!(!text.contains("192.168.8.102"));
        assert!(c.len() <= 12);
    }
}
