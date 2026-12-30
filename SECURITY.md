# Security Policy

## Supported versions

| Version | Supported |
|---|---|
| 1.0.x | ✅ |
| < 1.0 | ❌ |

## Reporting a vulnerability

Please **do not** open a public issue for security problems. Use GitHub's private vulnerability reporting on this repository (Security → Report a vulnerability) or contact the maintainer privately. Include steps to reproduce, affected version and potential impact. We aim to acknowledge within 72 hours.

## Security model & design decisions

Signal Finder is a **local-network appliance**: a single executable that talks to a Huawei modem on the local network and serves a dashboard on the LAN.

### What the app does to reduce risk

- **Read-only modem access.** Only login and GET endpoints for signal/status/info/traffic are used. No modem configuration is changed.
- **No telemetry / no external network calls.** Fonts, QR library, scripts and styles are bundled. Nothing is sent to the internet. The only outbound requests are HTTP requests to the modem address configured by the user.
- **Modem password never leaves the host.** Setup requests accept a password from the local browser over loopback/LAN, the server stores it in its config file, and API responses never include it (`/api/info` exposes only the host label). The settings form always renders the password field empty.
- **Setup is host-only.** `/api/setup/probe` and `/api/setup/connect` require the TCP peer to be loopback or one of the host's own interface addresses. Remote clients get `403 local_only`. A `--allow-remote-setup` flag exists for advanced scenarios (e.g. headless installation) and weakens this boundary deliberately.
- **Host header validation.** Setup endpoints reject requests whose `Host` header is not `localhost`, `127.0.0.1`, `::1` or one of the host's LAN IPv4 addresses. This blocks DNS-rebinding attacks against the setup API. Setup calls also require `Content-Type: application/json`, which cross-origin HTML forms cannot send without a CORS preflight (the server sends no CORS headers).
- **Strict browser hardening.** The UI is served with `Content-Security-Policy: default-src 'self'; script-src 'self'; ...; frame-ancestors 'none'`, plus `X-Content-Type-Options: nosniff`, `X-Frame-Options: DENY` and `Referrer-Policy: no-referrer`. There are no inline scripts and no external assets.
- **Sanitised rendering.** User-controlled data (place names, firmware strings) is escaped before insertion into HTML; JSON bodies are size-limited (64 KiB) and validated.
- **Network hygiene.** The HTTP client ignores system proxies (so requests to `192.168.x.x` always go directly), does not follow redirects, and uses bounded timeouts.
- **Login lockout protection.** The poller never retries a wrong password automatically; it stops and waits for new settings, avoiding modem account lockouts. Session-timeout errors (`125002/125003`) trigger a bounded fresh-session relogin.
- **Masked identifiers.** IMEI and serial number are masked in API responses before leaving the server.

### Known limitations / accepted risks

- **Plaintext password at rest.** The modem admin password is stored in `config.json` in the user's profile directory (mode `600` on Unix; user-profile ACLs on Windows). Disk encryption (BitLocker/FileVault) and OS account security protect it. Do not run on a shared PC if this is unacceptable.
- **LAN viewers are unauthenticated.** Anyone on the same Wi-Fi/LAN can view the dashboard, read device info (with masked IMEI/serial), and add/delete saved places. The dashboard is read-only; no modem configuration or password can be changed remotely. Do not expose port 8765 to the internet or untrusted networks.
- **HTTP, not HTTPS.** Local traffic between browser and app is unencrypted on the LAN. This matches how modem admin panels typically operate on the local network. Avoid untrusted Wi-Fi.
- **The modem itself is trusted only for data.** Parsing is defensive, but a compromised modem could return malicious strings; these are escaped and length-limited.
- **Service worker** caches only the app shell, never `/api/*` responses.

### Recommendations for installers

- Use the app on a trusted modem Wi-Fi/LAN only.
- When installing the firewall rule via `install.ps1`, restrict it to the **Private** profile (the script does this by default); never expose port 8765 on Public networks.
- Close the app when finished, or keep the PC physically controlled by the installer.
- If multiple people use the PC, use separate Windows accounts.
