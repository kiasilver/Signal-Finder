# Contributing to Signal Finder

Thanks for helping make Huawei modem installation easier! Contributions of all sizes are welcome: bug reports, compatibility data, UI improvements, translations and code.

## Ways to contribute

1. **Report a compatible / incompatible modem** — use the [modem compatibility issue template](.github/ISSUE_TEMPLATE/modem_compatibility.yml). Include model, firmware version, the login method that worked (if any), and the signal/status XML shapes with **IMEI, serial number, phone number and IP removed**.
2. **Report a bug** — use the bug report template; mention app version, OS, browser and whether you used the hosted LAN URL or localhost.
3. **Send a PR** — keep changes focused, add tests where relevant, and describe what you verified on real hardware (if available).

## Development setup

Requirements: Rust **1.80+**, Python 3 (only for the fake modem script), Node 22+ (only for the browser E2E script), Google Chrome (only for E2E).

```bash
git clone https://github.com/kiasilver/signal-finder.git
cd signal-finder

# Terminal 1: fake HiLink modem (dev only, password admin123)
python scripts/fake_modem.py --port 8099

# Terminal 2: run the app against it
cargo run -- --port 8766 --no-open --config-dir ./dev-config
# Open http://127.0.0.1:8766, enter 127.0.0.1:8099 and password admin123 in the wizard.
```

Rust tests:

```bash
cargo test --locked
```

Browser E2E (expects the app freshly started with an empty config dir against the fake modem on port 8099, listening on 8766):

```bash
node scripts/e2e_ui.mjs http://127.0.0.1:8766
```

The E2E script regenerates screenshots in `docs/screenshots/` and fails on any JS exception, console error or unexpected HTTP error.

## Project conventions

- **Backend:** no `unwrap()` on request/parse paths; return typed errors (`ModemError`). Never log or return the modem password. Keep the modem client read-only.
- **Security-sensitive changes:** don't weaken the loopback-only setup gate, Host-header check, CSP or escaping. Discuss larger changes in an issue first.
- **Frontend:** plain HTML/CSS/JS, no build step, no CDN, RTL-first, Persian user-facing copy, accessible labels (`aria-label`, keyboard support), works offline. Keep all user-controlled text escaped (`esc()`).
- **Assets:** everything embedded via `include_str!` / `include_bytes!` in `src/api.rs`; update `web/sw.js` cache version when static assets change.
- **Formatting:** standard `rustfmt` style is preferred (CI does not enforce it yet). Keep lines reasonably wrapped.

## Adding support for a new Huawei model

1. Capture `api/device/signal`, `api/monitoring/status`, `api/device/information` and login responses (sanitised).
2. Add new tag aliases in `src/modem/parser.rs` and a unit test with a fixture.
3. If the login flow is different, add a method in `src/modem/client.rs` and call it from `login()` **only** after protocol-level failures — never retry wrong passwords across methods.
4. If the flow needs a new endpoint, add it to the poller with caching and treat failures as non-fatal unless it's `/api/device/signal`.
5. Update `docs/COMPATIBILITY.md` and tests.

## Commits & PRs

- Conventional commit style is appreciated (`feat:`, `fix:`, `docs:`, `test:` …).
- Do not commit secrets, real modem configs, `places.json`, `_modem/`, or downloaded captures containing identifiers.
- PRs should pass `cargo test --locked` (CI runs it on Linux and builds on Windows; the release workflow publishes Windows and Linux binaries).

## Code of conduct

Be respectful and constructive. We're all here to make installations better.
