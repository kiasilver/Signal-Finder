# Signal Finder · سیگنال‌یاب

**رادار سیگنال، جهت‌یاب و داشبورد زنده برای مودم‌های هواوی — یک فایل `.exe`، بدون نصب، روی کامپیوتر و موبایل**

<p align="center">
  <a href="../../releases/latest"><img alt="Release" src="https://img.shields.io/github/v/release/kiasilver/signal-finder?style=flat-square&color=0ea5e9"></a>
  <a href="../../actions/workflows/ci.yml"><img alt="CI" src="https://img.shields.io/github/actions/workflow/status/kiasilver/signal-finder/ci.yml?branch=main&style=flat-square&label=CI"></a>
  <img alt="Rust" src="https://img.shields.io/badge/Rust-1.80%2B-orange?style=flat-square&logo=rust">
  <a href="LICENSE"><img alt="License" src="https://img.shields.io/badge/License-MIT-green?style=flat-square"></a>
  <img alt="Platform" src="https://img.shields.io/badge/Windows%20%7C%20Linux%20%7C%20macOS-10b981?style=flat-square">
</p>

<p align="center">
  <img src="docs/screenshots/dashboard-desktop.png" alt="داشبورد زنده Signal Finder" width="900">
</p>

---

## ✨ چرا Signal Finder؟

نصب‌کنندگان مودم و کاربران معمولی برای پیدا کردن **بهترین جهت و بهترین نقطه نصب مودم** به یک ابزار ساده، دقیق و همیشه در دسترس نیاز دارند. Signal Finder مستقیم به API محلی مودم هواوی وصل می‌شود و بدون هیچ سرور اینترنتی، همه‌چیز را روی شبکه خودتان نمایش می‌دهد:

- 📶 **داشبورد زنده 5G و LTE**: RSRP، SINR، RSRQ، باند، پهنای باند، Rank، CQI، ARFCN، PCI، eNodeB و امتیاز کیفیت از ۱۰۰
- 🧭 **جهت‌یاب ۳۶۰ درجه**: عقربه را بچرخان یا «اسکن ۳۶۰°» را بزن؛ میانگین سیگنال هر ۱۵ درجه ثبت و بهترین جهت نصب پیشنهاد می‌شود
- 🗼 **نقشه دکل‌ها و سلول‌ها**: بر اساس PCI سلول سرویس‌دهنده و همسایه‌ها، جهت تقریبی هر دکل روی دایره
- 📍 **مقایسه مکان‌ها**: ذخیره مکان‌ها (پشت‌بوم، پنجره، طبقه دوم…) با امتیاز، بهترین جهت و خروجی JSON
- 📈 **نمودار زنده**: RSRP و SINR در بازه ۹۰ ثانیه یا ۵ دقیقه + آمار بیشینه/میانگین
- 📱 **وب اپ موبایل + QR**: اسکن QR از صفحه کامپیوتر و استفاده روی گوشی/تبلت در همان وای‌فای + قابلیت «افزودن به صفحه اصلی»
- 🧙 **راه‌اندازی ۳ مرحله‌ای**: جستجوی خودکار مودم، تست رمز، اتصال — بدون تنظیم دستی
- 🔐 **کاملاً محلی و خصوصی**: هیچ داده‌ای به اینترنت ارسال نمی‌شود؛ برنامه فقط خواندنی است و تنظیمات مودم را تغییر نمی‌دهد
- 🌗 **تم تیره/روشن، فارسی RTL، فونت وزیرمتن** و رابط کاملاً واکنش‌گرا
- 📦 **یک فایل اجرایی مستقل**: فرانت‌اند، فونت، QR و همه‌چیز داخل `.exe` قرار دارد؛ به Python، Node یا مرورگر جداگانه نیاز نیست

| جهت‌یاب و اسکن ۳۶۰° | موبایل |
|---|---|
| ![جهت‌یاب](docs/screenshots/direction-desktop.png) | ![موبایل](docs/screenshots/mobile-dashboard.png) |

| دستگاه، مصرف داده و QR موبایل | راه‌اندازی گام‌به‌گام |
|---|---|
| ![دستگاه](docs/screenshots/device-desktop.png) | ![راه‌اندازی](docs/screenshots/01-setup-step1.png) |

---

## 🚀 شروع سریع (کاربران ویندوز)

### روش ۱ — دانلود فایل اجرایی (ساده‌ترین)

1. از بخش [Releases](../../releases/latest) فایل **`SignalFinder.exe`** (یا `SignalFinder-windows-x64.zip`) را دانلود کنید.
2. کامپیوتر را با کابل LAN یا وای‌فای به مودم هواوی وصل کنید و مودم را روشن کنید.
3. روی `SignalFinder.exe` دوبار کلیک کنید. مرورگر به‌صورت خودکار باز می‌شود و **جادوگر راه‌اندازی** مودم را پیدا می‌کند.
4. رمز مدیر مودم (معمولاً روی برچسب زیر مودم: `admin` یا رمز وای‌فای) را وارد کنید. تمام!

> اگر ویندوز از شما اجازه دسترسی شبکه خواست، برای پروفایل **Private** گزینه Allow را بزنید تا گوشی/تبلت هم بتواند وصل شود.

### روش ۲ — نصب حرفه‌ای برای شرکت‌های نصب مودم

اسکریپت نصب، برنامه را در پوشه کاربر نصب می‌کند، میان‌بر دسکتاپ و منوی استارت می‌سازد، در صورت دسترسی Administrator قانون فایروال برای پورت `8765` اضافه می‌کند و برنامه را اجرا می‌کند:

```powershell
# دانلود اسکریپت نصب و اجرا (از همین ریپو)
irm https://raw.githubusercontent.com/kiasilver/signal-finder/main/scripts/install.ps1 -OutFile install.ps1
powershell -ExecutionPolicy Bypass -File .\install.ps1
```

یا فایل `SignalFinder-windows-x64.zip` را باز کنید و `install.bat` را اجرا کنید (فایل exe کنار آن قرار دارد).

گزینه‌های مفید نصب:

```powershell
powershell -ExecutionPolicy Bypass -File .\install.ps1 -StartWithWindows   # اجرای خودکار با ویندوز
powershell -ExecutionPolicy Bypass -File .\install.ps1 -Port 8766           # پورت دلخواه
powershell -ExecutionPolicy Bypass -File .\install.ps1 -NoFirewall          # بدون افزودن قانون فایروال
```

حذف نصب: `scripts\uninstall.ps1` (با `-RemoveConfig` تنظیمات و مکان‌های ذخیره‌شده هم پاک می‌شوند).

### استفاده روی گوشی و تبلت

1. مطمئن شوید گوشی به **همان وای‌فای مودم** وصل است (نیازی به اینترنت نیست).
2. در صفحه «دستگاه و تنظیمات» کد QR را با دوربین گوشی اسکن کنید، یا آدرس `http://<IP-کامپیوتر>:8765` را در مرورگر گوشی باز کنید.
3. در مرورگر گوشی گزینه **«افزودن به صفحه اصلی»** را بزنید تا مثل یک اپ باز شود.

> کامپیوتری که Signal Finder روی آن اجرا شده باید روشن بماند و به مودم وصل باشد؛ گوشی از طریق همان کامپیوتر داده‌ها را می‌بیند. روی گوشی، تنظیمات مودم قابل تغییر نیست (فقط مشاهده، جهت‌یاب، ذخیره مکان و خروجی).

---

## 🧰 راهنمای نصب حرفه‌ای مودم (برای نصاب‌ها)

1. **قبل از نصب نهایی**، مودم را به همراه لپ‌تاپ/کامپیوتر به محل بیاورید و `SignalFinder.exe` را اجرا کنید.
2. در داشبورد، مقادیر **5G RSRP** و **SINR** را ببینید؛ امتیاز از ۱۰۰ و برچسب کیفی (عالی/خوب/متوسط/ضعیف) کمک می‌کند سریع تصمیم بگیرید.
3. وارد **جهت‌یاب سیگنال** شوید:
   - دکمه **«اسکن ۳۶۰°»** را بزنید و مودم را در هر جهت نمایش‌داده‌شده ۲.۶ ثانیه نگه دارید (یا خودتان عقربه را بچرخانید و در هر جهت ۱۵–۲۰ ثانیه صبر کنید).
   - بهترین جهت با ⭐ مشخص می‌شود؛ همان جهت را روی مودم علامت بزنید.
4. مودم را در چند نقطه (پشت‌بوم، پنجره، اتاق) امتحان کنید و هر بار در صفحه **«سلول‌ها و مکان‌ها»** با یک نام ذخیره کنید. بهترین مکان با 🏆 مشخص می‌شود و می‌توانید خروجی JSON بگیرید.
5. اگر پنل وب مودم یا برنامه‌هایی مثل **LTE H-Monitor** باز باشند، ممکن است نشست مودم را بگیرند؛ برنامه خودش دوباره وارد می‌شود و هشدار «تداخل نشست» را نشان می‌دهد. برای دقت بیشتر آن‌ها را ببندید.
6. QR موبایل را به مشتری نشان دهید تا خودش هم داشبورد زنده را روی گوشی ببیند.

---

## 📡 سازگاری با مودم‌های هواوی

Signal Finder برای خانواده **Huawei HiLink / EMUI** ساخته شده و با مودم **Huawei 5G CPE Max (N5368X)** روی سخت‌افزار واقعی تست شده است.

| روش ورود | وضعیت | توضیح |
|---|---|---|
| SCRAM-SHA256 (`challenge_login` + `authentication_login`) | ✅ تست واقعی + تست خودکار | فریمورهای جدید HiLink/EMUI (N5368X، 5G CPE Pro، AI Cube و…) |
| ورود قدیمی SHA256 (`user/login` با `password_type=4`) | ✅ تست با مودم شبیه‌سازی‌شده | روترهای HiLink قدیمی‌تر (B525، B618، B818 و…) |
| ورود قدیمی Base64 (`user/login` با `password_type=0`) | ✅ تست با مودم شبیه‌سازی‌شده | قدیمی‌ترین مودم‌های HiLink |

- مسیرهای داده: `api/device/signal`، `api/monitoring/status`، `api/device/information`، `api/monitoring/traffic-statistics`، `api/monitoring/month_statistics`
- پارسر بسیار انعطاف‌پذیر است: نام تگ‌های جایگزین، مقادیر بدون واحد، باند NR از روی ARFCN، حالت LTE-only و EN-DC از روی داده زنده تشخیص داده می‌شوند.
- ورود فقط روی **فریمورهای HiLink/EMUI** با API وب محلی تضمین می‌شود. بعضی مودم‌های بسیار قدیمی یا سازمانی API متفاوتی دارند؛ اگر مدل شما داده ناقص نشان داد، لطفاً [گزارش سازگاری](../../issues/new?template=modem_compatibility.yml) ثبت کنید.
- جزئیات کامل فنی: [docs/COMPATIBILITY.md](docs/COMPATIBILITY.md)

---

## ⚙️ گزینه‌های خط فرمان

```
SignalFinder.exe [OPTIONS]

  -p, --port <PORT>         پورت وب‌سرور (پیش‌فرض: 8765)
      --bind <ADDR>         آدرس شنود (پیش‌فرض: 0.0.0.0 — لوکال + شبکه محلی)
      --no-open             باز نکردن خودکار مرورگر
      --config-dir <DIR>    محل ذخیره config.json و places.json
      --allow-remote-setup  اجازه تغییر تنظیمات از دستگاه‌های دیگر شبکه (پیش‌فرض: خاموش)
  -h, --help                راهنما
  -V, --version             نسخه
```

**محل ذخیره تنظیمات:** در ویندوز `%APPDATA%\SignalFinder\`، در لینوکس `~/.config/SignalFinder/`، در مک `~/Library/Application Support/SignalFinder/` (یا مسیر `--config-dir` / متغیر `SIGNAL_FINDER_CONFIG_DIR`).

**پورت پیش‌فرض:** `http://127.0.0.1:8765` روی همان کامپیوتر و `http://<IP-شبکه-محلی>:8765` روی گوشی/تبلت.

---

## 🔐 امنیت و حریم خصوصی

- **بدون اینترنت، بدون تلمتری:** همه درخواست‌ها فقط بین مرورگر ↔ برنامه محلی ↔ مودم شما انجام می‌شود. فونت، QR و اسکریپت‌ها داخل خود برنامه هستند (بدون CDN).
- **دسترسی فقط خواندنی:** برنامه هیچ تنظیماتی را روی مودم تغییر نمی‌دهد؛ فقط ورود و دریافت اطلاعات.
- **رمز مودم** فقط روی همان کامپیوتر در `config.json` ذخیره می‌شود و هرگز به مرورگر (گوشی یا کامپیوتر) برمی‌گردد.
- **تغییر تنظیمات فقط از روی کامپیوتر میزبان:** endpointهای راه‌اندازی/تنظیمات از دستگاه‌های دیگر شبکه رد می‌شوند (مگر با فلگ `--allow-remote-setup`). هدر `Host` هم برای جلوگیری از DNS Rebinding بررسی می‌شود.
- **رمز عبور به‌صورت متن ساده** در فایل تنظیمات کاربر ذخیره می‌شود؛ دسترسی فایل روی لینوکس/مک محدود (600) است و در ویندوز در پوشه پروفایل کاربر قرار می‌گیرد. اگر کامپیوتر مشترک است، این نکته را در نظر بگیرید.
- **شبکه محلی شما:** هر کسی که به همان وای‌فای وصل باشد می‌تواند داشبورد را ببیند و «مکان» ذخیره کند (اطلاعات حساس مثل رمز یا IMEI کامل نمایش داده نمی‌شود). برنامه را روی وای‌فای عمومی اجرا نکنید.

گزارش آسیب‌پذیری: [SECURITY.md](SECURITY.md)

---

## 🛠️ ساخت از سورس

پیش‌نیاز: [Rust](https://rustup.rs) نسخه ۱٫۸۰ یا جدیدتر.

```bash
git clone https://github.com/kiasilver/signal-finder.git
cd signal-finder
cargo build --release --locked
# خروجی ویندوز: target\release\signal-finder.exe  (قابل تغییر نام به SignalFinder.exe)
# خروجی لینوکس/مک: target/release/signal-finder
```

فرانت‌اند در زمان کامپایل داخل باینری embed می‌شود (`include_str!` / `include_bytes!`)؛ برای تغییر UI فایل‌های `web/` را ویرایش و دوباره build کنید. وابستگی‌های جاوااسکریپت یا مرحله build جداگانه وجود ندارد.

### اجرای حالت توسعه

```bash
# ۱) مودم شبیه‌سازی‌شده (برای توسعه UI؛ رمز: admin123)
python scripts/fake_modem.py --port 8099

# ۲) اجرای برنامه با پوشه تنظیمات جدا
cargo run -- --port 8766 --no-open --config-dir ./dev-config
# سپس در جادوگر راه‌اندازی آدرس 127.0.0.1:8099 و رمز admin123 را وارد کنید
```

### تست‌ها

```bash
cargo test --locked          # ۳۲ تست: SCRAM، پارسر، ورود SCRAM/قدیمی، بازیابی نشست، API و poller
node scripts/e2e_ui.mjs      # ۳۸ بررسی مرورگر واقعی (Chrome headless) + تولید اسکرین‌شات‌ها
```

- `tests/modem_flow.rs` — کلاینت مودم در برابر مودم شبیه‌سازی‌شده (SCRAM، رمز اشتباه، Fallback قدیمی، نشست دزدیده‌شده)
- `tests/api_flow.rs` — کل چرخه: probe → setup/connect → poller → SSE → places → بازیابی پس از تداخل نشست
- `scripts/e2e_ui.mjs` — تست کامل UI: جادوگر راه‌اندازی، داشبورد، جهت‌یاب، مکان‌ها، QR، تم روشن، موبایل و بررسی نبود خطای JS

---

## 🗂️ ساختار پروژه

```
src/
  main.rs            نقطه ورود، CLI، اجرای سرور و باز کردن مرورگر
  api.rs             مسیرهای HTTP، API، SSE، سرو فایل‌های embed شده، امنیت
  poller.rs          حلقه نمونه‌گیری، ورود مجدد، backoff، مدیریت نشست
  state.rs           وضعیت مشترک، تاریخچه، مکان‌ها، broadcast رویدادها
  model.rs           مدل‌های داده JSON (Sample، LiveState، DeviceInfo، …)
  config.rs          خواندن/نوشتن اتمیک تنظیمات و اعتبارسنجی آدرس مودم
  netinfo.rs         تشخیص IP محلی و جستجوی خودکار مودم
  modem/
    client.rs        کلاینت HiLink (SCRAM + Fallbackهای قدیمی + probe)
    scram.rs         PBKDF2-HMAC-SHA256 و محاسبه clientproof هواوی
    parser.rs        پارسر انعطاف‌پذیر XMLهای HiLink/EMUI
web/                 UI (HTML/CSS/JS خالص، RTL، PWA) — داخل باینری embed می‌شود
scripts/             fake_modem.py، e2e_ui.mjs، install.ps1، install.bat، uninstall.ps1
tests/               تست‌های یکپارچگی Rust
docs/                API.md، COMPATIBILITY.md، اسکرین‌شات‌ها
.github/workflows/   CI و Release (Windows/Linux/macOS)
```

---

## 📚 مستندات بیشتر

- [docs/API.md](docs/API.md) — مستندات API داخلی (برای توسعه‌دهنده یا ساخت کلاینت دیگر)
- [docs/COMPATIBILITY.md](docs/COMPATIBILITY.md) — جزئیات پشتیبانی مودم‌ها، مسیرها، خطاها و محدودیت‌ها
- [SECURITY.md](SECURITY.md) — مدل امنیتی و گزارش آسیب‌پذیری
- [CONTRIBUTING.md](CONTRIBUTING.md) — راهنمای مشارکت
- [CHANGELOG.md](CHANGELOG.md) — تاریخچه تغییرات

---

## 🗺️ نقشه راه

- [ ] افزایش پوشش مدل‌های قدیمی‌تر (APIهای غیر HiLink و مودم‌های OEM)
- [ ] ذخیره تاریخچه نمونه‌ها روی دیسک برای گزارش‌های بلندمدت
- [ ] خروجی PDF/تصویری از گزارش نصب برای مشتری
- [ ] حالت نمایش (Demo) بدون مودم
- [ ] نسخه اندروید/iOS یا PWA کاملاً آفلاین

---

## 🤝 مشارکت

از Issue و Pull Request استقبال می‌شود! اگر مدل مودم جدیدی دارید، خروجی endpointهای `api/device/signal` و `api/monitoring/status` (با حذف IMEI/سریال) را در گزارش سازگاری قرار دهید. جزئیات در [CONTRIBUTING.md](CONTRIBUTING.md).

## 📄 مجوز

[MIT](LICENSE) © 2026 kiasilver — استفاده تجاری و شخصی آزاد است. مجوز اجزای شخص ثالث (فونت وزیرمتن OFL و کتابخانه QR MIT) در [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md) آمده است.

---

<details>
<summary><b>English summary</b></summary>

**Signal Finder** is a local-first signal radar and direction finder for Huawei HiLink/EMUI 4G/5G modems, shipped as a single Rust executable with an embedded, mobile-friendly Persian (RTL) web UI.

- **Run:** download `SignalFinder.exe` from Releases → connect the PC to the modem → double-click → follow the 3-step wizard → open the printed LAN URL / QR on a phone connected to the same Wi-Fi.
- **Features:** live 5G NR/LTE metrics and score, live charts, 360° direction scan with best-direction recommendation, PCI cell map, saved place comparison with JSON export, traffic/monthly usage, QR sharing + PWA assets, dark/light themes, auto-discovery, SCRAM-SHA256 login with legacy SHA256/Base64 fallbacks.
- **Privacy:** read-only modem access, no telemetry, no internet dependency, setup/config only allowed from the host computer.
- **Tested on:** Huawei 5G CPE Max N5368X (firmware 10.0.5.2). Other HiLink/EMUI models are supported by design and flexible parsing; legacy non-HiLink firmware may need a new adapter — please file a compatibility report.
- **Build:** `cargo build --release --locked` (Rust 1.80+). **Tests:** `cargo test --locked` and `node scripts/e2e_ui.mjs`.

</details>
