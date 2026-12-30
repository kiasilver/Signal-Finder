# Changelog

All notable changes to Signal Finder are documented here. Format follows [Keep a Changelog](https://keepachangelog.com/en/1.1.0/).

## [1.0.0] — 2026-12-30

### Added

- **Single-file Rust application** (`SignalFinder.exe` on Windows; Linux binary built in CI; macOS buildable from source) with an embedded, offline web UI — no Python/Node/runtime required.
- **First-run setup wizard** (3 steps): connect instructions, automatic Huawei modem discovery with manual address fallback, password entry with friendly error handling, connection test and success summary.
- **Live dashboard:** 5G NR and LTE anchor KPI cards (RSRP, RSRQ, SINR, band/bandwidth, Rank, CQI, ARFCN, PCI, eNodeB), 0–100 signal score ring, live RSRP/SINR chart (90 s / 5 min windows), connection summary, real-time traffic and monthly usage.
- **Direction finder:** 24-sector compass dial, drag/input/±15° heading controls, guided 360° auto scan with per-sector averaging and best-direction recommendation, optional audio beep feedback.
- **Cells & places:** PCI polar map with serving/neighbor table, save/compare measured locations, best-place highlight and JSON export.
- **Device page:** modem identity (IMEI/serial masked), firmware/hardware info, protocol, latency, traffic/monthly counters, mobile connection QR + LAN URL, connection settings, help/compatibility notes.
- **Mobile web + PWA assets:** responsive layout, bottom navigation, QR sharing, manifest, icons, service worker, standalone install hint.
- **Dual themes:** polished dark and light themes, RTL Persian UI with bundled Vazirmatn font.
- **Modern Huawei HiLink/EMUI client:** SCRAM-SHA256 login (PBKDF2-HMAC-SHA256 + Huawei's SCRAMJS variant), automatic fallbacks to legacy SHA256 and Base64 logins, persistent keep-alive HTTP, rotating verification tokens, single-session contention recovery with fresh-session relogin, wrong-password/lockout protection.
- **Tolerant XML parsers** for signal/status/device/traffic/month endpoints across firmware variants; NR band derived from ARFCN; EN-DC inferred from live data; LTE-only fallback.
- **Local discovery:** gateway + subnet + common Huawei address probing in parallel; LAN IP detection; primary LAN URL for phones/tablets.
- **Security:** loopback/host-only setup API with Host-header (DNS rebinding) validation, JSON-only POSTs, strict CSP and security headers, read-only modem access, no telemetry, 64 KiB body limit, atomic config writes with 0600 permissions on Unix.
- **Windows installer scripts:** `install.ps1` / `install.bat` (per-user install, shortcuts, optional startup and Private-profile firewall rule) and `uninstall.ps1`.
- **Tests & tooling:** 32 Rust unit/integration tests against fake HiLink modems, 38-check headless Chrome E2E script, developer fake modem simulator, CI workflow and GitHub Release workflow (Windows + Linux).
- **Documentation:** Persian README, API reference, compatibility guide, security policy, contributing guide, third-party notices and screenshots.

### Verified

- Real hardware: Huawei 5G CPE Max **N5368X** (`10.0.5.2(H1SP9C43)`) — SCRAM-SHA256 login, NR n78 + LTE B3 signal, device info, traffic/month statistics.
- Browser E2E on desktop (1500×1150) and mobile (390×844): 38/38 checks passed with zero JS exceptions.
