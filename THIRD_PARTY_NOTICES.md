# Third-party notices

Signal Finder bundles the following third-party assets inside its single executable / web UI:

| Component | Use | License | Source |
|---|---|---|---|
| [Vazirmatn](https://github.com/rastikerdar/vazirmatn) font (variable woff2, Arabic + Latin subsets) | Persian/Latin UI typography | SIL Open Font License 1.1 — see [licenses/Vazirmatn-OFL.txt](licenses/Vazirmatn-OFL.txt) | fontsource / Vazirmatn project |
| [qrcode-generator](https://github.com/kazuhikoarase/qrcode-generator) v1.4.4 (`web/static/qr.js`, minified via jsDelivr) | QR code for opening the dashboard on a phone/tablet | MIT — see [licenses/qrcode-generator-LICENSE.txt](licenses/qrcode-generator-LICENSE.txt) | Kazuhiko Arase |

Rust crates are listed in `Cargo.lock` with their respective licenses (Axum, Tokio, Reqwest, Serde, HMAC, SHA-2, Roxmltree, etc. — predominantly MIT / Apache-2.0).
