# مستندات API داخلی

سرور محلی Signal Finder روی `http://127.0.0.1:8765` (و آدرس LAN کامپیوتر) گوش می‌دهد. همه پاسخ‌ها JSON با کلیدهای camelCase هستند، به‌جز صفحه اصلی و فایل‌های استاتیک.

## قالب خطا

```json
{ "ok": false, "errorCode": "wrong_password", "error": "Incorrect modem admin password. (code 108006)", "apiCode": "108006" }
```

- `errorCode` برای نمایش پیام مناسب در UI استفاده می‌شود (`wrong_password`, `locked_out`, `rate_limited`, `unreachable`, `timeout`, `not_huawei`, `unsupported_endpoint`, `protocol`, `session_expired`, `invalid_host`, `password_required`, `local_only`, `forbidden_host`, `storage_error`, `not_found`).
- `error` متن فنی انگلیسی است. `apiCode` کد خام مودم (در صورت وجود).

---

## `GET /api/health`

```json
{ "ok": true, "name": "signal-finder", "version": "1.0.0", "history": 42 }
```

## `GET /api/info`

اطلاعات کلی برنامه، شبکه محلی و وضعیت پیکربندی (بدون رمز مودم).

```json
{
  "version": "1.0.0",
  "name": "Signal Finder",
  "configured": true,
  "modemHost": "192.168.8.1",
  "port": 80,
  "pollIntervalMs": 500,
  "intervalBounds": [250, 5000],
  "lanIp": "192.168.8.102",
  "lanAvailable": true,
  "lanPort": 8765,
  "lanUrl": "http://192.168.8.102:8765",
  "lanUrls": ["http://192.168.8.102:8765"],
  "localUrl": "http://127.0.0.1:8765",
  "clientIsLocal": true,
  "allowRemoteSetup": false,
  "platform": "windows",
  "binary": "SignalFinder.exe",
  "historyCap": 14400
}
```

`clientIsLocal` وقتی `true` است که درخواست از خود کامپیوتر میزبان آمده باشد (loopback یا یکی از IPهای همین دستگاه) یا سرور با `--allow-remote-setup` اجرا شده باشد.

## `GET /api/live`

آخرین نمونه، تاریخچه اخیر (حداکثر ۲۴۰ نمونه) و وضعیت زنده.

```json
{
  "sample": {
    "ts": 1798653260755,
    "endc": true,
    "conn": "901",
    "plmn": "43235",
    "nr": {
      "rsrp": -59, "rsrq": -10, "sinr": 23, "arfcn": 643333,
      "band": "n78", "freqMhz": 3650, "bw": "100MHz",
      "rank": 2, "cqi": 15, "bler": 18, "ulBw": "100MHz"
    },
    "lte": {
      "rsrp": -64, "rsrq": -10, "sinr": -3, "rssi": -26,
      "band": 3, "earfcn": 1800, "pci": 126, "enodeb": "0171332",
      "cellId": "0171332-013", "tac": "32472", "dlBw": "20MHz",
      "tm": "TM[4]", "cqi": 8, "neighbors": [254, 495, 17]
    }
  },
  "history": [ /* همان ساختار sample، قدیمی → جدید */ ],
  "state": {
    "configured": true, "ok": true, "connecting": false, "count": 120,
    "error": null, "errorCode": null, "contention": false, "okRate": 1.0,
    "latencyMs": 38.2, "intervalMs": 500, "serverTs": 1798653261000,
    "lastOkTs": 1798653260755, "protocol": "scram-sha256",
    "modemHost": "192.168.8.1",
    "status": { "connectionStatus": "901", "networkType": 19, "networkTypeEx": 1011, "endcRaw": true, "signalIconNr": 5, "signalIcon": 5, "simStatus": 1, "serviceStatus": 2, "roaming": false, "wifiUsers": 0, "maxWifiUsers": 64 },
    "device": { "deviceName": "N5368X", "productFamily": "LTE", "hardwareVersion": "WDUCCPR0LNR", "softwareVersion": "10.0.5.2(H1SP9C43)", "webUiVersion": "WEBUI 10.0.5.1(W2SP11C43)", "workMode": "LTE", "supportMode": "LTE|WCDMA|GSM", "classify": "cpe", "mccmnc": "43235", "uptimeSec": 7577, "imeiMasked": "864********6180", "serialMasked": "MTQ*********1074" },
    "traffic": { "downloadRate": 27546897, "uploadRate": 385797, "currentDownload": 101661572905, "currentUpload": 2083602498, "totalDownload": 101661572905, "totalUpload": 2083602498, "connectTimeSec": 6638 },
    "month": { "monthDownload": 101661572905, "monthUpload": 2083602498, "dayUsed": 103745175403, "monthDurationSec": 6638, "lastClear": "2026-12-29" }
  }
}
```

`ok` وقتی `true` است که آخرین نمونه موفق در بازه `max(6s, 3×interval + 1.5s)` گذشته باشد. `contention` یعنی در ۲۰ ثانیه اخیر خطای نشست رخ داده و نرخ موفقیت زیر ۹۰٪ است.

## `GET /api/stream` (Server-Sent Events)

هر رویداد یک خط `data: <json>` است. دو نوع رویداد:

```json
{ "type": "sample", "sample": { /* Sample */ }, "state": { /* LiveState */ } }
{ "type": "state",  "state": { /* LiveState */ } }
```

- پس از اتصال، فوراً یک رویداد `state` ارسال می‌شود.
- هر نمونه جدید یک رویداد `sample` (همراه وضعیت) تولید می‌کند.
- تغییرات وضعیت (اتصال، خطا، شروع مجدد، تنظیمات) رویداد `state` می‌فرستند.
- Keep-alive هر ۱۵ ثانیه. مرورگرها به‌صورت خودکار دوباره وصل می‌شوند؛ UI علاوه بر SSE هر ۱.۵ ثانیه `/api/live` را هم برای اطمینان صدا می‌زند.

## مکان‌ها

### `GET /api/places`
```json
{ "places": [ { "id": "p1798653260000-1", "name": "پشت‌بوم", "ts": 1798653260000, "nrBest": -75, "nrAvg": -81, "nrSinr": 12, "lteRsrp": -70.5, "score": 64, "bestAngle": 38, "nrBand": "n78", "lteBand": 3 } ] }
```

### `POST /api/places`
بدنه: فیلدهای مکان به‌جز `id` و `ts` (سرور خودش تولید می‌کند). `name` الزامی و حداکثر ۸۰ کاراکتر؛ حداکثر ۳۰۰ مکان.
پاسخ `200`: `{ "ok": true, "places": [...] }` — خطای اعتبارسنجی: `400` با `errorCode: "invalid_place"`.

### `POST /api/places/delete`
بدنه: `{ "id": "p1798653260000-1" }` → `{ "ok": true, "places": [...] }`.

مکان‌ها در `places.json` کنار `config.json` ذخیره می‌شوند. این endpointها برای همه دستگاه‌های شبکه محلی باز هستند (کاربر گوشی هم می‌تواند مکان ذخیره کند).

---

## راه‌اندازی و تنظیمات

این endpointها فقط از کامپیوتر میزبان پذیرفته می‌شوند، هدر `Host` باید `localhost`/`127.0.0.1` یا یکی از IPهای محلی همین دستگاه باشد، و `Content-Type: application/json` لازم است.

### `POST /api/setup/probe`

بدنه: `{}` برای جستجوی خودکار، یا `{ "host": "192.168.8.1" }` (پذیرش `http://`، `/` انتهایی و `:port`).

```json
{
  "ok": true,
  "candidates": [
    { "host": "192.168.8.1", "port": 80, "url": "http://192.168.8.1", "reachable": true, "huawei": true, "latencyMs": 12.4, "error": null }
  ]
}
```

جستجوی خودکار: گیت‌وی‌های فعال سیستم + `x.y.z.1` هر اینترفیس + آدرس‌های رایج هواوی (`192.168.8.1`, `192.168.1.1`, `192.168.0.1`, `192.168.100.1`, `192.168.3.1`, `192.168.18.1`, `192.168.9.1`, `10.0.0.1`, `172.16.0.1`) به‌صورت موازی (حداکثر ۱۲ آدرس، timeout حدود ۱٫۱ ثانیه). مودم هواوی با پاسخ `SesTokInfo` شامل `<TokInfo>` و `<SesInfo>` شناسایی می‌شود.

### `POST /api/setup/connect`

بدنه:
```json
{ "host": "192.168.8.1", "password": "admin", "username": "admin", "intervalMs": 500 }
```
- `password` اختیاری است فقط وقتی `host:port` با تنظیمات فعلی یکسان باشد (برای تغییر فاصله نمونه‌گیری بدون وارد کردن مجدد رمز).
- `intervalMs` در بازه `250..5000` محدود می‌شود؛ `username` پیش‌فرض `admin`.
- سرور ورود را واقعاً تست می‌کند، اطلاعات دستگاه و اولین نمونه را می‌گیرد و فقط در صورت موفقیت تنظیمات را ذخیره می‌کند.

پاسخ موفق:
```json
{ "ok": true, "host": "192.168.8.1", "port": 80, "protocol": "scram-sha256", "pollIntervalMs": 500, "device": { /* DeviceInfo */ }, "sample": { /* Sample */ } }
```
پاسخ خطا: `422` (رمز/مودم/پروتکل) یا `502` (شبکه/Timeout) یا `403` (`local_only` / `forbidden_host`) با قالب خطای استاندارد.

### نمونه با curl

```bash
# بررسی سلامت
curl http://127.0.0.1:8765/api/health

# اتصال به مودم (فقط از روی همان کامپیوتر)
curl -X POST http://127.0.0.1:8765/api/setup/connect \
  -H "Content-Type: application/json" \
  -d '{"host":"192.168.8.1","password":"YOUR_MODEM_PASSWORD","intervalMs":500}'

# مشاهده داده زنده
curl http://127.0.0.1:8765/api/live

# گوش دادن به رویدادهای لحظه‌ای
curl -N http://127.0.0.1:8765/api/stream
```

---

## فایل‌های استاتیک

| مسیر | توضیح |
|---|---|
| `/` | صفحه اصلی (HTML embed شده) |
| `/static/app.css`, `/static/app.js` | UI (بدون build) |
| `/static/qr.js` | کتابخانه QR (MIT) |
| `/static/fonts/vazirmatn-*.woff2` | فونت وزیرمتن |
| `/static/icons/*` | آیکون‌ها |
| `/manifest.webmanifest` | مانیفست PWA |
| `/sw.js` | Service Worker (کش پوسته برنامه؛ APIها هرگز کش نمی‌شوند) |

پاسخ‌های HTML/استاتیک هدرهای امنیتی دارند: `Content-Security-Policy` سخت‌گیرانه (`script-src 'self'`)، `X-Content-Type-Options: nosniff`، `X-Frame-Options: DENY`، `Referrer-Policy: no-referrer` و `Cache-Control: no-cache`.
