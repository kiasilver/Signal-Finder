/* ==========================================================================
   Signal Finder — frontend application (vanilla JS, no build step, offline)
   ========================================================================== */
(function () {
  'use strict';

  // ------------------------------------------------------------------ helpers
  const $ = (id) => document.getElementById(id);
  const $$ = (sel, root = document) => Array.from(root.querySelectorAll(sel));
  const clamp = (v, a, b) => Math.max(a, Math.min(b, v));
  const avg = (arr) => (arr.length ? arr.reduce((a, b) => a + b, 0) / arr.length : null);
  const rad = (d) => (d * Math.PI) / 180;
  const norm360 = (d) => ((d % 360) + 360) % 360;
  const round1 = (v) => Math.round(v * 10) / 10;
  const esc = (s) => String(s == null ? '' : s).replace(/[&<>"']/g, (c) => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#39;' }[c]));
  const debounce = (fn, ms) => { let t; return (...a) => { clearTimeout(t); t = setTimeout(() => fn(...a), ms); }; };
  const safeGet = (k) => { try { return window.localStorage.getItem(k); } catch (e) { return null; } };
  const safeSet = (k, v) => { try { window.localStorage.setItem(k, v); } catch (e) { /* private mode */ } };

  const BINS = 24, BIN_DEG = 360 / BINS, SCAN_DWELL = 2600;
  const RING_C = 2 * Math.PI * 58;

  const PALETTES = {
    dark: { primary: '#38bdf8', accent: '#818cf8', excellent: '#34d399', goodQ: '#a3e635', fair: '#fbbf24', weak: '#fb923c', poor: '#f87171', dim: '#687b9f', pink: '#f472b6', best: '#fbbf24', orange: '#fb923c', teal: '#2dd4bf' },
    light: { primary: '#0284c7', accent: '#4f46e5', excellent: '#059669', goodQ: '#65a30d', fair: '#d97706', weak: '#ea580c', poor: '#dc2626', dim: '#8293ad', pink: '#db2777', best: '#b45309', orange: '#ea580c', teal: '#0d9488' }
  };
  const P = () => PALETTES[document.documentElement.dataset.theme === 'light' ? 'light' : 'dark'];

  let CV = {};
  function refreshCanvasColors() {
    const cs = getComputedStyle(document.documentElement);
    CV = {};
    ['nr', 'lte', 'nr-sinr', 'lte-sinr', 'bg1', 'bg2', 'ring', 'grid', 'text', 'muted', 'dim', 'empty', 'needle', 'modem1', 'modem2', 'modem-stroke', 'modem-text', 'hub', 'sector-ink'].forEach((k) => {
      CV[k] = cs.getPropertyValue('--c-' + k).trim() || '#888888';
    });
  }
  function hexA(hex, a) {
    const h = String(hex || '').replace('#', '');
    if (h.length !== 6) return hex;
    const n = parseInt(h, 16);
    return `rgba(${(n >> 16) & 255},${(n >> 8) & 255},${n & 255},${a})`;
  }

  // ------------------------------------------------------------- formatting
  function fmt(v, d = 0) {
    if (v === null || v === undefined || v === '' || Number.isNaN(Number(v))) return '—';
    const n = Number(v);
    return n.toFixed(d).replace(/\.0+$/, '');
  }
  function fmtBytes(n) {
    if (n === null || n === undefined || !isFinite(Number(n))) return '—';
    const units = ['B', 'KB', 'MB', 'GB', 'TB'];
    let v = Math.max(0, Number(n)), i = 0;
    while (v >= 1024 && i < units.length - 1) { v /= 1024; i++; }
    const s = i === 0 ? String(Math.round(v)) : (v >= 100 ? v.toFixed(0) : v >= 10 ? v.toFixed(1) : v.toFixed(2));
    return s + ' ' + units[i];
  }
  function fmtRate(bps) {
    if (bps === null || bps === undefined) return '—';
    return fmtBytes(bps) + '/s';
  }
  function fmtDuration(sec) {
    if (sec === null || sec === undefined || !isFinite(Number(sec))) return '—';
    const s = Math.max(0, Math.round(Number(sec)));
    const d = Math.floor(s / 86400), h = Math.floor((s % 86400) / 3600), m = Math.floor((s % 3600) / 60);
    if (d > 0) return `${d} روز و ${h} ساعت`;
    if (h > 0) return `${h} ساعت و ${m} دقیقه`;
    if (m > 0) return `${m} دقیقه`;
    return `${s} ثانیه`;
  }
  function fmtTime(ts) {
    if (!ts) return '—';
    try { return new Date(ts).toLocaleTimeString('fa-IR', { hour: '2-digit', minute: '2-digit', second: '2-digit' }); } catch (e) { return new Date(ts).toLocaleTimeString(); }
  }
  function fmtDateTime(ts) {
    if (!ts) return '—';
    try {
      const d = new Date(ts);
      return d.toLocaleDateString('fa-IR', { month: '2-digit', day: '2-digit' }) + ' ' + d.toLocaleTimeString('fa-IR', { hour: '2-digit', minute: '2-digit' });
    } catch (e) { return new Date(ts).toLocaleString(); }
  }
  const PROTOCOL_NAMES = { 'scram-sha256': 'SCRAM-SHA256', 'legacy-sha256': 'Login قدیمی (SHA256)', 'legacy-base64': 'Login قدیمی (Base64)' };
  function protocolLabel(p) { return PROTOCOL_NAMES[p] || '—'; }
  const OPERATORS = { '43211': 'همراه اول', '43235': 'ایرانسل', '43220': 'رایتل' };
  function formatOperator(plmn) {
    const p = String(plmn || '').trim();
    if (!p) return '—';
    let code = p.replace(/[^0-9]/g, '');
    if (code.length === 5) code = code.slice(0, 3) + code.slice(3);
    const pretty = code.length >= 5 ? code.slice(0, 3) + '-' + code.slice(3) : code;
    const op = OPERATORS[code.slice(0, 5)];
    return op ? `${op} (${pretty})` : `شبکه ${pretty}`;
  }

  // ----------------------------------------------------------- quality colors
  function rsrpColor(v) {
    const p = P();
    if (v === null || v === undefined) return p.dim;
    if (v >= -80) return p.excellent;
    if (v >= -90) return p.goodQ;
    if (v >= -100) return p.fair;
    if (v >= -110) return p.weak;
    return p.poor;
  }
  function sinrColor(v) {
    const p = P();
    if (v === null || v === undefined) return p.dim;
    if (v >= 20) return p.excellent;
    if (v >= 13) return p.goodQ;
    if (v >= 5) return p.fair;
    if (v >= 0) return p.weak;
    return p.poor;
  }
  function rsrpLabel(v) {
    if (v === null || v === undefined) return '—';
    if (v >= -80) return 'عالی';
    if (v >= -90) return 'خوب';
    if (v >= -100) return 'متوسط';
    if (v >= -110) return 'ضعیف';
    return 'خیلی ضعیف';
  }
  function scoreOf(rsrp, sinr) {
    if (rsrp === null || rsrp === undefined) return null;
    const s1 = clamp(((rsrp + 120) / 60) * 100, 0, 100);
    const s2 = (sinr === null || sinr === undefined) ? 50 : clamp(((sinr + 10) / 40) * 100, 0, 100);
    return Math.round(s1 * 0.6 + s2 * 0.4);
  }
  function scoreColor(s) {
    const p = P();
    if (s === null || s === undefined) return p.dim;
    if (s >= 75) return p.excellent;
    if (s >= 55) return p.goodQ;
    if (s >= 35) return p.fair;
    return p.poor;
  }
  function scoreLabel(s) {
    if (s === null || s === undefined) return '—';
    if (s >= 75) return 'عالی';
    if (s >= 55) return 'خوب';
    if (s >= 35) return 'متوسط';
    return 'ضعیف';
  }
  function currentQuality(smp) {
    if (!smp) return { rsrp: null, sinr: null, source: null };
    const nr = smp.nr || {};
    if (smp.endc && nr.rsrp !== null && nr.rsrp !== undefined) return { rsrp: nr.rsrp, sinr: nr.sinr, source: 'nr' };
    const lte = smp.lte || {};
    if (lte.rsrp !== null && lte.rsrp !== undefined) return { rsrp: lte.rsrp, sinr: lte.sinr, source: 'lte' };
    return { rsrp: null, sinr: null, source: null };
  }
  function isConnected() {
    const s = state.latest;
    const conn = (s && s.conn) || (state.live && state.live.status && state.live.status.connectionStatus) || '';
    if (conn === '901') return true;
    if (!conn && s && s.lte && s.lte.rsrp !== null && s.lte.rsrp !== undefined) return true;
    return false;
  }

  // ------------------------------------------------------------- app state
  const PAGE_META = {
    dashboard: { title: 'داشبورد زنده', sub: 'پایش لحظه‌ای سیگنال 5G و LTE' },
    direction: { title: 'جهت‌یاب سیگنال', sub: 'بهترین جهت نصب مودم را پیدا کن' },
    cells: { title: 'سلول‌ها و مکان‌ها', sub: 'نقشه دکل‌ها و مقایسه موقعیت‌های نصب' },
    device: { title: 'دستگاه و تنظیمات', sub: 'مشخصات مودم، مصرف داده و اتصال موبایل' }
  };

  function makeBin() { return { n: 0, rsrp: 0, sinr: 0, lte: 0, maxRsrp: -999, maxSinr: -999, maxLte: -999 }; }
  function emptyBins() { return Array.from({ length: BINS }, makeBin); }
  function newPci(serving) { return { n: 0, bestRsrp: -999, bestAngle: null, angles: {}, serving: !!serving, rsrpSum: 0, rsrpN: 0 }; }

  const state = {
    info: null,
    live: null,
    latest: null,
    local: [],
    lastTs: 0,
    page: 'dashboard',
    theme: 'dark',
    beep: false,
    audioCtx: null,
    beepLast: 0,
    heading: 0,
    bins: emptyBins(),
    pci: {},
    scan: null,
    places: [],
    chartRange: 90,
    lastChartReset: 0,
    sse: null,
    sseOpen: false,
    serverDown: false,
    lastPollWall: 0,
    lastMsgWall: 0,
    warnDismissedUntil: 0,
    towersDirty: true,
    dialDirty: true,
    chartDirty: true,
    wizard: { step: 1, candidates: [], selected: null, probing: false, connecting: false, hasConfig: false, probed: false, lastResult: null },
    modalOpen: null
  };

  // ------------------------------------------------------------- API layer
  const ERROR_TEXT = {
    wrong_password: 'رمز عبور مودم اشتباه است. رمز پنل مدیریت (که روی برچسب زیر مودم نوشته شده) را بررسی کن.',
    locked_out: 'به دلیل تلاش‌های ناموفق زیاد، مودم ورود را موقتاً قفل کرده است. چند دقیقه صبر کن و دوباره تلاش کن.',
    rate_limited: 'مودم مشغول است یا ورود دیگری در جریان است. پنل وب مودم و برنامه‌های دیگر را ببند و دوباره تلاش کن.',
    unreachable: 'به مودم دسترسی نداریم. مطمئن شو کامپیوتر به وای‌فای یا کابل LAN مودم وصل است و آدرس درست است.',
    timeout: 'مودم پاسخ نداد. اتصال شبکه را بررسی کن و دوباره تلاش کن.',
    not_huawei: 'این دستگاه شبیه مودم هواوی (HiLink / EMUI) نیست. آدرس را بررسی کن یا مدل مودم را گزارش بده.',
    unsupported_endpoint: 'این مودم با رابط API موردنیاز سازگار نیست. اگر مدل شما هواوی است، لطفاً گزارش سازگاری ثبت کن.',
    protocol: 'مودم پاسخ غیرمنتظره داد. پنل وب مودم را ببند و دوباره تلاش کن؛ اگر ادامه داشت، مدل و نسخه فریمور را گزارش بده.',
    session_expired: 'نشست مودم توسط کلاینت دیگری گرفته شد؛ برنامه خودش دوباره وارد می‌شود.',
    invalid_host: 'آدرس مودم درست نیست. نمونه درست: 192.168.8.1',
    password_required: 'برای مودم جدید باید رمز عبور را وارد کنی.',
    local_only: 'تغییر تنظیمات فقط از روی کامپیوتری که Signal Finder روی آن اجرا شده امکان‌پذیر است.',
    storage_error: 'ذخیره تنظیمات روی دیسک ممکن نشد.',
    http: 'خطای ارتباطی با سرور محلی.'
  };
  function errText(e) {
    if (!e) return 'خطای ناشناخته';
    if (e.code && ERROR_TEXT[e.code]) return ERROR_TEXT[e.code];
    if (e.code === 'not_found') return 'این سرویس روی سرور محلی پیدا نشد.';
    return e.message || String(e);
  }
  async function api(path, opts = {}) {
    const r = await fetch(path, Object.assign({ cache: 'no-store' }, opts));
    let j = null;
    try { j = await r.json(); } catch (_) { /* non-JSON */ }
    if (!r.ok || (j && j.ok === false)) {
      const err = new Error((j && j.error) || ('HTTP ' + r.status));
      err.code = (j && j.errorCode) || 'http';
      err.status = r.status;
      throw err;
    }
    return j || {};
  }
  function postJson(path, body) {
    return api(path, { method: 'POST', headers: { 'Content-Type': 'application/json' }, body: JSON.stringify(body || {}) });
  }

  // ------------------------------------------------------------- toast & loading
  let toastTimer = null;
  function toast(msg) {
    const t = $('toast');
    if (!t) return;
    t.textContent = msg;
    t.classList.add('show');
    clearTimeout(toastTimer);
    toastTimer = setTimeout(() => t.classList.remove('show'), 2600);
  }
  function setBtnLoading(btn, loading, text) {
    if (!btn) return;
    if (loading) {
      if (!btn.dataset.originalHtml) btn.dataset.originalHtml = btn.innerHTML;
      btn.disabled = true;
      btn.innerHTML = '<span class="spin"></span><span>' + esc(text || 'لطفاً صبر کن…') + '</span>';
    } else {
      btn.disabled = false;
      if (btn.dataset.originalHtml) { btn.innerHTML = btn.dataset.originalHtml; delete btn.dataset.originalHtml; }
    }
  }
  function hideSplash() {
    const sp = $('splash');
    if (!sp) return;
    sp.classList.add('hide');
    setTimeout(() => { if (sp.parentNode) sp.parentNode.removeChild(sp); }, 500);
  }

  // ------------------------------------------------------------- theme / beep
  function applyTheme(theme, first) {
    state.theme = theme === 'light' ? 'light' : 'dark';
    document.documentElement.dataset.theme = state.theme;
    safeSet('sf.theme', state.theme);
    const meta = document.querySelector('meta[name="theme-color"]');
    if (meta) meta.content = state.theme === 'light' ? '#eef3f9' : '#070c18';
    const use = $('btnTheme').querySelector('use');
    if (use) use.setAttribute('href', state.theme === 'light' ? '#i-moon' : '#i-sun');
    $('btnTheme').title = state.theme === 'light' ? 'فعال کردن تم تیره' : 'فعال کردن تم روشن';
    refreshCanvasColors();
    if (!first) { renderKpis(); redrawPage(true); }
  }
  function updateBeepBtn() {
    const b = $('btnBeep');
    b.classList.toggle('active', state.beep);
    b.querySelector('use').setAttribute('href', state.beep ? '#i-volume' : '#i-volume-off');
    b.title = state.beep ? 'بیپ صوتی روشن است (برای خاموش کردن کلیک کن)' : 'بیپ صوتی خاموش است (برای روشن کردن کلیک کن)';
  }
  function ensureAudio() {
    if (!state.audioCtx) {
      try { state.audioCtx = new (window.AudioContext || window.webkitAudioContext)(); } catch (e) { state.audioCtx = null; }
    }
    if (state.audioCtx && state.audioCtx.state === 'suspended') state.audioCtx.resume().catch(() => {});
  }
  function maybeBeep(score) {
    if (!state.beep || score === null || score === undefined) return;
    const now = performance.now();
    const interval = 1100 - score * 9;
    if (now - state.beepLast < Math.max(180, interval)) return;
    state.beepLast = now;
    ensureAudio();
    const ac = state.audioCtx;
    if (!ac) return;
    try {
      const o = ac.createOscillator(), g = ac.createGain();
      o.type = 'sine';
      o.frequency.value = 380 + score * 8;
      g.gain.value = 0.0001;
      o.connect(g); g.connect(ac.destination);
      const t = ac.currentTime;
      g.gain.exponentialRampToValueAtTime(0.1, t + 0.012);
      g.gain.exponentialRampToValueAtTime(0.0001, t + 0.09);
      o.start(t); o.stop(t + 0.1);
    } catch (e) { /* ignore audio errors */ }
  }

  // ------------------------------------------------------------- navigation
  function pageFromHash() {
    const h = location.hash.replace('#', '');
    return PAGE_META[h] ? h : null;
  }
  function setPage(page, silent) {
    if (!PAGE_META[page]) page = 'dashboard';
    state.page = page;
    $$('.page').forEach((el) => el.classList.toggle('active', el.id === 'page-' + page));
    $$('.nav-item, .bn-item').forEach((b) => {
      const on = b.dataset.page === page;
      b.classList.toggle('active', on);
      if (on) b.setAttribute('aria-current', 'page'); else b.removeAttribute('aria-current');
    });
    $('pageTitle').textContent = PAGE_META[page].title;
    $('pageSubtitle').textContent = PAGE_META[page].sub;
    if (!silent && pageFromHash() !== page) {
      try { history.replaceState(null, '', '#' + page); } catch (e) { /* file:// etc. */ }
    }
    window.scrollTo(0, 0);
    redrawPage(page === 'dashboard' || page === 'direction' || page === 'cells');
  }
  function redrawPage(refreshColors) {
    if (refreshColors) refreshCanvasColors();
    if (state.page === 'dashboard') { drawChart(); }
    else if (state.page === 'direction') { drawDial(); state.dialDirty = false; }
    else if (state.page === 'cells') { drawTowers(); state.towersDirty = false; }
  }

  // ------------------------------------------------------------- info / QR
  function renderQr(el, text) {
    if (!el) return;
    try {
      if (typeof qrcode === 'function') {
        const qr = qrcode(0, 'M');
        qr.addData(text);
        qr.make();
        el.innerHTML = qr.createSvgTag({ cellSize: 4, margin: 1, scalable: true });
        return;
      }
    } catch (e) { /* fall through */ }
    el.innerHTML = '';
  }
  function applyInfo() {
    const info = state.info;
    if (!info) return;
    $('sideVersion').textContent = info.version || '1.0.0';
    $('setHost').value = info.modemHost || '';
    if (info.pollIntervalMs) {
      const sel = $('setInterval');
      if ($$('option', sel).some((o) => Number(o.value) === Number(info.pollIntervalMs))) sel.value = String(info.pollIntervalMs);
    }
    const local = !!info.clientIsLocal;
    $('settingsForm').classList.toggle('hidden', !local);
    $('remoteSettingsNote').classList.toggle('hidden', local);
    $('settingsBadge').textContent = local ? 'فقط این کامپیوتر' : 'فقط روی کامپیوتر سرور';
    $('lanUnavailable').classList.toggle('hidden', !!info.lanUrl);
    $('qrUnavailable').classList.toggle('hidden', !!info.lanUrl);
    $('remoteClientNote').classList.toggle('hidden', local);
    const url = info.lanUrl || null;
    $('lanUrlText').textContent = url || '—';
    $('qrModalUrl').textContent = url || '—';
    $('qrBox').innerHTML = '';
    $('qrModalBox').innerHTML = '';
    if (url) { renderQr($('qrBox'), url); renderQr($('qrModalBox'), url); }
    $('btnShare').title = url ? 'اتصال از موبایل: ' + url : 'اتصال از موبایل';
    if (!local) {
      // Remote (phone/tablet) visitors cannot change settings; keep the button useful.
      $('settingsBadge').title = 'برای تغییر تنظیمات از کامپیوتر سرور استفاده کن';
    }
    if (state.live) renderStatePills();
  }
  async function refreshInfo() {
    try { state.info = await api('/api/info'); applyInfo(); } catch (e) { /* keep old info */ }
  }

  // ------------------------------------------------------------- live state
  function applyState(st) {
    if (!st) return;
    state.live = st;
    if (st.intervalMs) $('sideInterval').textContent = 'هر ' + (st.intervalMs / 1000) + ' ثانیه';
    if (state.info) state.info.configured = !!st.configured;
    renderStatePills();
    renderNotices();
    renderDevicePanel();
  }

  function renderStatePills() {
    const st = state.live || {};
    const p = P();
    const conn = $('pillConn'), connText = conn.querySelector('.pill-text');
    const side = $('sideStatus'), sideText = $('sideStatusText');
    let cls = '', text = '', sideCls = '', sideLabel = '';
    if (state.serverDown) { cls = 'bad'; text = 'سرور محلی قطع است'; sideCls = 'bad'; sideLabel = 'سرور محلی قطع است'; }
    else if (!st.configured) { cls = ''; text = 'پیکربندی نشده'; sideCls = ''; sideLabel = 'در انتظار راه‌اندازی'; }
    else if (st.connecting && !st.ok) { cls = 'warn'; text = 'در حال اتصال به مودم…'; sideCls = 'connecting'; sideLabel = 'در حال اتصال…'; }
    else if (st.ok) {
      const netUp = isConnected();
      cls = 'ok'; text = netUp ? 'مودم آنلاین' : 'مودم آنلاین · اینترنت قطع'; sideCls = 'ok'; sideLabel = netUp ? 'مودم آنلاین' : 'مودم آنلاین · اینترنت قطع';
    } else {
      cls = 'bad';
      text = st.errorCode === 'wrong_password' ? 'رمز مودم اشتباه است'
        : st.errorCode === 'locked_out' ? 'ورود به مودم قفل شده'
          : st.errorCode === 'not_huawei' || st.errorCode === 'unsupported_endpoint' || st.errorCode === 'protocol' ? 'مودم پاسخ معتبر نمی‌دهد'
            : 'ارتباط با مودم قطع';
      sideCls = 'bad'; sideLabel = text;
    }
    conn.className = 'pill ' + cls;
    connText.textContent = text;
    conn.title = st.error || '';
    side.className = 'side-status ' + sideCls;
    sideText.textContent = sideLabel;
    $('sideHost').textContent = st.modemHost || (state.info && state.info.modemHost) || '—';

    // Network type pill
    const net = $('pillNet'), netText = net.querySelector('.pill-text');
    const s = state.latest;
    if (st.ok && s) {
      const nrActive = !!(s.endc && s.nr && s.nr.rsrp !== null && s.nr.rsrp !== undefined);
      const up = isConnected();
      net.className = 'pill ' + (nrActive ? 'nr' : (!up ? 'bad' : ''));
      netText.textContent = nrActive ? '5G NSA' : (up ? '4G LTE' : 'اینترنت قطع');
      net.title = nrActive ? ('باند ' + ((s.nr && s.nr.band) || '—')) : 'شبکه LTE';
    } else {
      net.className = 'pill';
      netText.textContent = '—';
      net.title = '';
    }

    // Latency / health pill
    const rate = $('pillRate');
    rate.style.color = '';
    if (st.ok && st.contention) {
      rate.textContent = 'موفقیت ' + Math.round((st.okRate || 0) * 100) + '٪';
      rate.style.color = p.fair;
      rate.title = 'تداخل نشست: ' + Math.round((st.okRate || 0) * 100) + '٪ نمونه‌ها موفق بوده‌اند';
    } else if (st.ok) {
      rate.textContent = '⚡ ' + Math.round(st.latencyMs || 0) + ' ms';
      rate.title = 'تأخیر پاسخ مودم: ' + Math.round(st.latencyMs || 0) + ' میلی‌ثانیه · فاصله نمونه‌گیری: ' + st.intervalMs + 'ms' + (state.sseOpen ? ' · به‌روزرسانی لحظه‌ای (SSE)' : '');
    } else if (st.configured && st.connecting && !state.serverDown) {
      rate.textContent = '…';
      rate.title = 'در حال اتصال به مودم';
    } else {
      rate.textContent = '—';
      rate.title = 'تأخیر پاسخ مودم';
    }
    $('sideLatency').textContent = (st.ok && st.latencyMs) ? Math.round(st.latencyMs) + ' ms' : '—';
    $('sideInterval').textContent = st.intervalMs ? 'هر ' + (st.intervalMs / 1000) + ' ثانیه' : '—';
  }

  function renderNotices() {
    const st = state.live || {};
    const connecting = $('connectingNotice'), offline = $('offlineNotice'), contention = $('contentionNotice');
    if (state.serverDown) {
      connecting.classList.add('hidden');
      contention.classList.add('hidden');
      offline.classList.remove('hidden');
      $('offlineNoticeTitle').textContent = 'سرور محلی قطع است';
      $('offlineNoticeText').textContent = 'ارتباط با برنامه Signal Finder برقرار نیست. مطمئن شو پنجره برنامه روی کامپیوتر باز است؛ صفحه خودش دوباره وصل می‌شود.';
      return;
    }
    connecting.classList.toggle('hidden', !(st.configured && st.connecting && !st.ok));
    const showOffline = !!(st.configured && !st.ok && !st.connecting);
    offline.classList.toggle('hidden', !showOffline);
    if (showOffline) {
      let title = 'ارتباط با مودم قطع است';
      if (st.errorCode === 'wrong_password') title = 'رمز عبور مودم اشتباه است';
      else if (st.errorCode === 'locked_out') title = 'ورود به مودم موقتاً قفل شده است';
      else if (st.errorCode === 'not_huawei' || st.errorCode === 'unsupported_endpoint' || st.errorCode === 'protocol') title = 'مودم پاسخ معتبر نمی‌دهد';
      else if (st.errorCode === 'unreachable' || st.errorCode === 'timeout') title = 'ارتباط با مودم قطع است · در حال تلاش مجدد';
      $('offlineNoticeTitle').textContent = title;
      $('offlineNoticeText').textContent = st.errorCode ? errText({ code: st.errorCode }) : (st.error || 'در حال تلاش مجدد برای اتصال به مودم…');
    }
    const showContention = !!(st.contention && st.configured && Date.now() > state.warnDismissedUntil);
    contention.classList.toggle('hidden', !showContention);
  }

  // ------------------------------------------------------------- device panel
  function renderDevicePanel() {
    const st = state.live || {};
    const d = st.device, tr = st.traffic, mo = st.month;
    $('devProtocol').textContent = protocolLabel(st.protocol);
    $('devName').textContent = (d && d.deviceName) || '—';
    $('devFamily').textContent = d ? ([d.classify, d.productFamily, d.supportMode].filter(Boolean).join(' · ') || '—') : '—';
    $('devFirmware').textContent = (d && d.softwareVersion) || '—';
    $('devHardware').textContent = (d && d.hardwareVersion) || '—';
    $('devWebui').textContent = (d && d.webUiVersion) || '—';
    $('devWork').textContent = d ? ([d.workMode, d.supportMode].filter(Boolean).join(' · ') || '—') : '—';
    $('devUptime').textContent = (d && d.uptimeSec !== null && d.uptimeSec !== undefined) ? fmtDuration(d.uptimeSec) : '—';
    $('devImei').textContent = (d && d.imeiMasked) || '—';
    $('devSerial').textContent = (d && d.serialMasked) || '—';
    $('devHost').textContent = st.modemHost || '—';
    $('devLatency').textContent = (st.ok && st.latencyMs) ? Math.round(st.latencyMs) + ' ms' : '—';
    $('devLastSeen').textContent = st.lastOkTs ? fmtTime(st.lastOkTs) : '—';
    $('usageBadge').textContent = tr ? 'به‌روز' : '—';
    $('usageBadge').className = 'badge' + (tr ? ' accent' : '');
    $('trDownRate').textContent = tr ? fmtRate(tr.downloadRate) : '—';
    $('trUpRate').textContent = tr ? fmtRate(tr.uploadRate) : '—';
    $('trToday').textContent = mo ? fmtBytes(mo.dayUsed) : '—';
    $('trMonth').textContent = mo ? (fmtBytes(mo.monthDownload) + ' / ' + fmtBytes(mo.monthUpload)) : '—';
    $('trTotal').textContent = tr ? (fmtBytes(tr.totalDownload) + ' / ' + fmtBytes(tr.totalUpload)) : '—';
    $('trUptime').textContent = tr ? fmtDuration(tr.connectTimeSec) : '—';
    $('trLastClear').textContent = (mo && mo.lastClear) || '—';
  }

  // ------------------------------------------------------------- KPIs / summary
  function setColor(el, color) {
    if (!el) return;
    el.style.color = color || '';
  }
  function renderKpis() {
    const s = state.latest;
    const st = state.live || {};
    const p = P();
    const nr = (s && s.endc && s.nr) ? s.nr : null;
    const hasNr = !!(nr && nr.rsrp !== null && nr.rsrp !== undefined);
    const q = currentQuality(s);
    const score = scoreOf(q.rsrp, q.sinr);

    // ---- 5G NR
    if (hasNr) {
      const col = rsrpColor(nr.rsrp);
      $('nrRsrp').textContent = fmt(nr.rsrp, 0);
      setColor($('nrRsrp'), col);
      $('nrLabel').textContent = rsrpLabel(nr.rsrp);
      $('nrLabel').style.background = hexA(col, 0.15);
      $('nrLabel').style.color = col;
      $('nrFill').style.width = clamp(((nr.rsrp + 120) / 55) * 100, 0, 100) + '%';
      $('nrFill').style.background = col;
      $('nrSinr').innerHTML = fmt(nr.sinr, 0) + '<small> dB</small>';
      setColor($('nrSinr'), sinrColor(nr.sinr));
      $('nrRsrq').innerHTML = fmt(nr.rsrq, 0) + '<small> dB</small>';
      $('nrBand').innerHTML = esc(nr.band || '—') + (nr.bw ? ' <small>' + esc(nr.bw) + '</small>' : '');
      $('nrRank').textContent = fmt(nr.rank, 0);
      $('nrCqi').textContent = fmt(nr.cqi, 0);
      $('nrArfcn').innerHTML = (nr.arfcn !== null && nr.arfcn !== undefined ? esc(nr.arfcn) : '—') + (nr.freqMhz ? ' <small>· ' + esc(nr.freqMhz) + ' MHz</small>' : '');
      $('nrBadge').textContent = nr.band ? (nr.band + (nr.bw ? ' · ' + nr.bw : '')) : 'NR';
    } else {
      $('nrRsrp').textContent = '—';
      setColor($('nrRsrp'), '');
      $('nrLabel').textContent = s ? '5G فعال نیست' : 'بدون داده';
      $('nrLabel').style.background = '';
      $('nrLabel').style.color = '';
      $('nrFill').style.width = '0%';
      $('nrFill').style.background = 'var(--dim)';
      ['nrSinr', 'nrRsrq', 'nrBand', 'nrRank', 'nrCqi', 'nrArfcn'].forEach((id) => { $(id).textContent = '—'; setColor($(id), ''); });
      $('nrBadge').textContent = 'NR';
    }

    // ---- LTE
    const lte = s && s.lte;
    const hasLte = !!(lte && lte.rsrp !== null && lte.rsrp !== undefined);
    if (hasLte) {
      const col = rsrpColor(lte.rsrp);
      $('lteRsrp').textContent = fmt(lte.rsrp, 0);
      setColor($('lteRsrp'), col);
      $('lteLabel').textContent = rsrpLabel(lte.rsrp);
      $('lteLabel').style.background = hexA(col, 0.15);
      $('lteLabel').style.color = col;
      $('lteFill').style.width = clamp(((lte.rsrp + 120) / 55) * 100, 0, 100) + '%';
      $('lteFill').style.background = col;
      $('lteSinr').innerHTML = fmt(lte.sinr, 0) + '<small> dB</small>';
      setColor($('lteSinr'), sinrColor(lte.sinr));
      $('lteRsrq').innerHTML = fmt(lte.rsrq, 0) + '<small> dB</small>';
      $('lteBand').innerHTML = (lte.band !== null && lte.band !== undefined ? 'B' + esc(lte.band) : '—') + (lte.dlBw ? ' <small>' + esc(lte.dlBw) + '</small>' : '');
      $('ltePci').textContent = (lte.pci !== null && lte.pci !== undefined) ? lte.pci : '—';
      $('lteEnb').textContent = lte.enodeb || '—';
      $('lteEarfcn').textContent = (lte.earfcn !== null && lte.earfcn !== undefined) ? lte.earfcn : '—';
      $('lteBadge').textContent = lte.tm || 'LTE';
    } else {
      $('lteRsrp').textContent = '—';
      setColor($('lteRsrp'), '');
      $('lteLabel').textContent = s ? 'بدون داده LTE' : 'بدون داده';
      $('lteLabel').style.background = '';
      $('lteLabel').style.color = '';
      $('lteFill').style.width = '0%';
      $('lteFill').style.background = 'var(--dim)';
      ['lteSinr', 'lteRsrq', 'lteBand', 'ltePci', 'lteEnb', 'lteEarfcn'].forEach((id) => { $(id).textContent = '—'; setColor($(id), ''); });
      $('lteBadge').textContent = 'LTE';
    }

    // ---- Score ring
    const scCol = scoreColor(score);
    $('scoreVal').textContent = score === null ? '—' : String(score);
    setColor($('scoreVal'), scCol);
    const arc = $('scoreArc');
    arc.style.strokeDashoffset = String(RING_C * (1 - (score === null ? 0 : score) / 100));
    arc.style.stroke = score === null ? 'var(--dim)' : scCol;
    $('scoreLabel').textContent = score === null ? 'بدون داده' : scoreLabel(score);
    $('scoreLabel').style.background = score === null ? '' : hexA(scCol, 0.15);
    $('scoreLabel').style.color = score === null ? '' : scCol;
    $('scoreTrend').textContent = q.source === 'nr' ? 'بر پایه 5G' : (q.source === 'lte' ? 'بر پایه LTE' : '—');
    let hint;
    if (!s) hint = 'در حال دریافت داده از مودم…';
    else if (score === null) hint = 'داده سیگنال هنوز کامل نیست؛ چند لحظه صبر کن.';
    else if (q.source === 'nr') {
      if (score >= 75) hint = 'سیگنال 5G عالیه! جای فعلی را حفظ کن و برای نصب نهایی همین جهت را انتخاب کن.';
      else if (score >= 55) hint = 'سیگنال 5G خوبه؛ برای بهتر شدن، جهت مودم را کمی تغییر بده یا جای بالاتری امتحان کن.';
      else hint = 'سیگنال 5G ضعیفه؛ حتماً جهت مودم را عوض کن یا جای بهتری (پشت‌بوم / پنجره) امتحان کن.';
    } else {
      hint = '5G فعال نیست و مودم روی LTE کار می‌کند. جهت را تغییر بده یا جای بهتری را امتحان کن.';
    }
    $('scoreHint').textContent = hint;

    // ---- best direction
    const bb = bestBin();
    const bestHtml = (bb && bb.n >= 2)
      ? `⭐ بهترین جهت اندازه‌گیری‌شده: <b class="num">${Math.round(bb.idx * BIN_DEG + BIN_DEG / 2)}°</b> · میانگین RSRP <b class="num" style="color:${rsrpColor(bb.mean)}">${fmt(bb.mean, 0)} dBm</b> · SINR <b class="num">${fmt(bb.sinr, 0)} dB</b> <span>(${bb.n} نمونه)</span>`
      : '';
    ['bestDir', 'bestDirSide'].forEach((id) => {
      const el = $(id);
      el.classList.toggle('hidden', !bestHtml);
      el.innerHTML = bestHtml;
    });

    // ---- Connection summary
    const nrActive = hasNr && s.endc;
    const up = isConnected();
    $('sumNet').textContent = !s ? '—' : (nrActive ? '5G NSA فعال (EN-DC)' : (up ? 'LTE (4G) — 5G فعال نیست' : 'اینترنت قطع'));
    const badge = $('sumNetBadge');
    badge.textContent = !s ? '—' : (nrActive ? '5G' : (up ? '4G' : 'قطع'));
    badge.className = 'badge' + (nrActive ? ' accent' : (s && !up ? ' success' : ''));
    if (s && !up && !nrActive) badge.className = 'badge';
    let bandText = '—';
    if (nrActive) {
      bandText = [nr.band || 'NR', nr.bw].filter(Boolean).join(' ');
      if (hasLte && lte.band !== null && lte.band !== undefined) bandText += ` + LTE B${lte.band}`;
    } else if (hasLte) {
      bandText = `LTE B${lte.band !== null && lte.band !== undefined ? lte.band : '—'}${lte.dlBw ? ' ' + lte.dlBw : ''}`;
    }
    $('sumBand').textContent = bandText;
    $('sumCell').textContent = (hasLte && lte.pci !== null && lte.pci !== undefined) ? ('PCI ' + lte.pci + (lte.enodeb ? ' · eNB ' + lte.enodeb : '')) : '—';
    $('sumPlmn').textContent = s ? formatOperator(s.plmn) : '—';
    $('sumProto').textContent = protocolLabel(st.protocol);
    $('sumDown').textContent = st.traffic ? fmtRate(st.traffic.downloadRate) : '—';
    $('sumUp').textContent = st.traffic ? fmtRate(st.traffic.uploadRate) : '—';
    $('sumToday').textContent = st.month ? fmtBytes(st.month.dayUsed) : '—';
    $('sumUptime').textContent = st.traffic ? fmtDuration(st.traffic.connectTimeSec) : '—';

    // ---- Direction mini metrics
    $('dirNr').textContent = hasNr ? fmt(nr.rsrp, 0) + ' dBm' : '—';
    setColor($('dirNr'), hasNr ? rsrpColor(nr.rsrp) : '');
    $('dirLte').textContent = hasLte ? fmt(lte.rsrp, 0) + ' dBm' : '—';
    setColor($('dirLte'), hasLte ? rsrpColor(lte.rsrp) : '');
    $('dirSinr').textContent = q.sinr !== null && q.sinr !== undefined ? fmt(q.sinr, 0) + ' dB' : '—';
    setColor($('dirSinr'), q.sinr !== null && q.sinr !== undefined ? sinrColor(q.sinr) : '');
    $('dirScore').textContent = score === null ? '—' : String(score);
    setColor($('dirScore'), scCol);

    updateBinInfo();
    state.dialDirty = true;
  }

  // ------------------------------------------------------------- sample ingestion
  function pushCompact(smp) {
    const c = {
      ts: smp.ts,
      nrRsrp: (smp.endc && smp.nr) ? (smp.nr.rsrp ?? null) : null,
      nrSinr: (smp.endc && smp.nr) ? (smp.nr.sinr ?? null) : null,
      lteRsrp: smp.lte ? (smp.lte.rsrp ?? null) : null,
      lteSinr: smp.lte ? (smp.lte.sinr ?? null) : null
    };
    state.local.push(c);
    if (state.local.length > 2400) state.local.splice(0, state.local.length - 2400);
    return c;
  }
  function addToBins(smp, q) {
    if (q.rsrp === null || q.rsrp === undefined) return;
    const idx = Math.floor(norm360(state.heading) / BIN_DEG) % BINS;
    const b = state.bins[idx];
    b.n++;
    if (q.source === 'nr') {
      b.rsrp += q.rsrp; b.sinr += (q.sinr || 0);
      if (q.rsrp > b.maxRsrp) b.maxRsrp = q.rsrp;
      if ((q.sinr ?? -99) > b.maxSinr) b.maxSinr = q.sinr ?? -99;
      if (smp.lte && smp.lte.rsrp !== null && smp.lte.rsrp !== undefined) {
        b.lte += smp.lte.rsrp;
        if (smp.lte.rsrp > b.maxLte) b.maxLte = smp.lte.rsrp;
      }
    } else {
      b.lte += q.rsrp;
      if (q.rsrp > b.maxLte) b.maxLte = q.rsrp;
      b.rsrp += q.rsrp; b.sinr += (q.sinr || 0);
      if (q.rsrp > b.maxRsrp) b.maxRsrp = q.rsrp;
      if ((q.sinr ?? -99) > b.maxSinr) b.maxSinr = q.sinr ?? -99;
    }
  }
  function recordPci(smp) {
    const lte = smp.lte;
    if (!lte) return;
    const h = Math.round(norm360(state.heading)) % 360;
    let changed = false;
    if (lte.pci !== null && lte.pci !== undefined && lte.rsrp !== null && lte.rsrp !== undefined) {
      const p = state.pci[lte.pci] || (state.pci[lte.pci] = newPci(true));
      p.serving = true; p.n++; p.rsrpSum += lte.rsrp; p.rsrpN++;
      p.angles[h] = (p.angles[h] || 0) + 1;
      if (lte.rsrp > p.bestRsrp) { p.bestRsrp = lte.rsrp; p.bestAngle = h; }
      changed = true;
    }
    (lte.neighbors || []).forEach((n) => {
      if (n === lte.pci) return;
      const p = state.pci[n] || (state.pci[n] = newPci(false));
      p.n++;
      p.angles[h] = (p.angles[h] || 0) + 1;
      changed = true;
    });
    if (changed) state.towersDirty = true;
  }
  function ingest(smp) {
    if (!smp || typeof smp.ts !== 'number' || smp.ts <= state.lastTs) return;
    state.lastTs = smp.ts;
    state.latest = smp;
    pushCompact(smp);
    const q = currentQuality(smp);
    addToBins(smp, q);
    recordPci(smp);
    renderKpis();
    maybeBeep(scoreOf(q.rsrp, q.sinr));
    state.chartDirty = true;
    if (state.page === 'direction') { drawDial(); state.dialDirty = false; }
  }

  async function pollLive() {
    try {
      const j = await api('/api/live');
      state.serverDown = false;
      state.lastPollWall = performance.now();
      if (j.state) applyState(j.state);
      const hist = Array.isArray(j.history) ? j.history : [];
      if (state.lastTs === 0 && hist.length) {
        // Seed the chart + KPIs with server history. Do not add old samples to
        // direction bins, otherwise a reload would distort measurements.
        state.local = [];
        hist.forEach((h) => pushCompact(h));
        const last = hist[hist.length - 1];
        state.latest = last;
        state.lastTs = last.ts;
        renderKpis();
        state.towersDirty = true;
        state.chartDirty = true;
        if (state.page === 'dashboard') drawChart();
      } else if (hist.length) {
        hist.forEach((h) => ingest(h));
        if (j.sample && j.sample.ts > state.lastTs) ingest(j.sample);
      } else if (state.lastTs === 0 && j.sample) {
        ingest(j.sample);
      }
    } catch (e) {
      if (!state.serverDown) {
        state.serverDown = true;
        state.sseOpen = false;
        renderStatePills();
        renderNotices();
      }
    }
  }

  function startSSE() {
    if (state.sse || !window.EventSource) return;
    try {
      const es = new EventSource('/api/stream');
      state.sse = es;
      es.onopen = () => { state.sseOpen = true; state.serverDown = false; };
      es.onmessage = (ev) => {
        let m;
        try { m = JSON.parse(ev.data); } catch (_) { return; }
        state.lastMsgWall = performance.now();
        if (state.serverDown) { state.serverDown = false; }
        if (m.type === 'sample' && m.sample) {
          if (m.state) applyState(m.state);
          ingest(m.sample);
        } else if (m.type === 'state' && m.state) {
          applyState(m.state);
        }
      };
      es.onerror = () => { state.sseOpen = false; };
    } catch (e) { state.sse = null; }
  }

  // ------------------------------------------------------------- direction finder
  function makeBinIndex() { return Math.floor(norm360(state.heading) / BIN_DEG) % BINS; }
  function updateBinInfo() {
    const idx = makeBinIndex();
    const b = state.bins[idx] || makeBin();
    $('binCount').textContent = String(b.n);
    const el = $('binAvg');
    if (b.n > 0) { el.textContent = fmt(b.rsrp / b.n, 0) + ' dBm'; setColor(el, rsrpColor(b.rsrp / b.n)); }
    else { el.textContent = '—'; setColor(el, ''); }
  }
  function bestBin() {
    const mk = (minN) => state.bins.map((b, i) => (b.n >= minN ? { idx: i, mean: b.rsrp / b.n, sinr: b.sinr / b.n, max: b.maxRsrp, n: b.n } : null)).filter(Boolean);
    let pool = mk(2);
    if (!pool.length) pool = mk(1);
    if (!pool.length) return null;
    return pool.reduce((a, c) => (c.mean > a.mean ? c : a));
  }
  function mostFrequentAngle(angles) {
    let best = null, bestC = -1;
    Object.keys(angles || {}).forEach((a) => { if (angles[a] > bestC) { bestC = angles[a]; best = Number(a); } });
    return best;
  }
  function setHeading(d, fromScan) {
    state.heading = Math.round(norm360(Number(d) || 0)) % 360;
    $('headingVal').textContent = String(state.heading);
    if (document.activeElement !== $('headingInput')) $('headingInput').value = String(state.heading);
    updateBinInfo();
    if (!fromScan && state.scan && state.scan.active) stopScan(false);
    state.dialDirty = true;
    state.towersDirty = true;
    if (state.page === 'direction') { drawDial(); state.dialDirty = false; }
    if (state.page === 'cells') { drawTowers(); state.towersDirty = false; }
  }
  function showScanResult(html) {
    const res = $('scanResult');
    res.innerHTML = html;
    res.classList.remove('hidden');
  }
  function hideScanResult() { $('scanResult').classList.add('hidden'); $('scanResult').innerHTML = ''; }
  function startScan() {
    state.scan = { active: true, idx: 0, t0: performance.now() };
    $('btnScan').disabled = true;
    $('scanBanner').classList.add('show');
    hideScanResult();
    gotoScanStep(0);
  }
  function gotoScanStep(i) {
    if (!state.scan) return;
    state.scan.idx = i;
    state.scan.t0 = performance.now();
    setHeading(i * BIN_DEG, true);
    $('scanAngle').textContent = Math.round(i * BIN_DEG) + '°';
    $('scanProg').style.width = (i / BINS * 100) + '%';
    $('scanTimer').textContent = '';
    updateBinInfo();
    state.dialDirty = true;
    if (state.page === 'direction') { drawDial(); state.dialDirty = false; }
  }
  function finishScan() {
    if (state.scan) state.scan.active = false;
    $('btnScan').disabled = false;
    $('scanBanner').classList.remove('show');
    $('scanProg').style.width = '100%';
    const bb = bestBin();
    if (bb && bb.n >= 1) {
      const angle = Math.round(bb.idx * BIN_DEG + BIN_DEG / 2);
      showScanResult(`<svg class="ico"><use href="#i-check"/></svg><div><b>اسکن تمام شد — بهترین جهت: <span class="num">${angle}°</span></b><span>میانگین RSRP <b class="num" style="color:${rsrpColor(bb.mean)}">${fmt(bb.mean, 0)} dBm</b> · SINR <b class="num">${fmt(bb.sinr, 0)} dB</b> · ${bb.n} نمونه. مودم را در نصب نهایی رو به همین جهت بگیر.</span></div>`);
      if (bb.n >= 2) setHeading(angle, true);
    } else {
      showScanResult('<svg class="ico"><use href="#i-alert"/></svg><div><b>نمونه‌ای ثبت نشد</b><span>اتصال مودم را بررسی کن و دوباره تلاش کن.</span></div>');
    }
    state.dialDirty = true;
    state.towersDirty = true;
    if (state.page === 'direction') { drawDial(); state.dialDirty = false; }
    if (state.page === 'cells') { drawTowers(); state.towersDirty = false; }
  }
  function stopScan(showMsg = true) {
    if (!state.scan || !state.scan.active) { if (showMsg) $('scanBanner').classList.remove('show'); return; }
    state.scan.active = false;
    $('btnScan').disabled = false;
    $('scanBanner').classList.remove('show');
    state.dialDirty = true;
    if (showMsg) toast('اسکن متوقف شد');
  }
  function scanTimerTick() {
    if (!state.scan || !state.scan.active) return;
    const elapsed = performance.now() - state.scan.t0;
    const remain = Math.max(0, SCAN_DWELL - elapsed);
    $('scanTimer').textContent = '· ' + (remain / 1000).toFixed(1) + ' ثانیه';
    if (remain <= 0) {
      if (state.scan.idx + 1 < BINS) gotoScanStep(state.scan.idx + 1);
      else finishScan();
    }
  }
  function resetDialState() {
    if (state.scan) state.scan.active = false;
    $('btnScan').disabled = false;
    $('scanBanner').classList.remove('show');
    $('scanProg').style.width = '0%';
    hideScanResult();
    state.bins = emptyBins();
    state.pci = {};
    state.towersDirty = true;
    setHeading(0, true);
    updateBinInfo();
    if (state.page === 'direction') drawDial();
    if (state.page === 'cells') drawTowers();
  }

  function drawDial() {
    const cv = $('dial');
    if (!cv || cv.offsetParent === null) return;
    const ctx = cv.getContext('2d');
    ctx.direction = 'ltr';
    const W = cv.width, C = W / 2, R = C - 14;
    const p = P();
    ctx.clearRect(0, 0, W, W);

    // background disc
    const g = ctx.createRadialGradient(C, C, R * 0.08, C, C, R);
    g.addColorStop(0, CV.bg1); g.addColorStop(1, CV.bg2);
    ctx.fillStyle = g;
    ctx.beginPath(); ctx.arc(C, C, R, 0, Math.PI * 2); ctx.fill();

    // rings
    ctx.strokeStyle = CV.ring; ctx.lineWidth = 3;
    ctx.beginPath(); ctx.arc(C, C, R * 0.995, 0, Math.PI * 2); ctx.stroke();
    ctx.lineWidth = 2;
    ctx.beginPath(); ctx.arc(C, C, R * 0.63, 0, Math.PI * 2); ctx.stroke();

    // ticks
    for (let d = 0; d < 360; d += 5) {
      const a = rad(d - 90);
      const major = d % 45 === 0, mid = d % 15 === 0;
      const r1 = R * 0.995, r2 = R * (major ? 0.925 : (mid ? 0.952 : 0.974));
      ctx.strokeStyle = major ? CV.muted : CV.muted;
      ctx.globalAlpha = major ? 0.95 : (mid ? 0.5 : 0.22);
      ctx.lineWidth = major ? 4 : (mid ? 2.6 : 1.6);
      ctx.beginPath(); ctx.moveTo(C + Math.cos(a) * r1, C + Math.sin(a) * r1); ctx.lineTo(C + Math.cos(a) * r2, C + Math.sin(a) * r2); ctx.stroke();
    }
    ctx.globalAlpha = 1;

    // labels
    ctx.fillStyle = CV.text; ctx.textAlign = 'center'; ctx.textBaseline = 'middle';
    ctx.font = '700 29px Vazirmatn, Tahoma, sans-serif';
    const labels = { 0: '0°', 90: '90°', 180: '180°', 270: '270°' };
    Object.keys(labels).forEach((d) => {
      const a = rad(Number(d) - 90), rr = R * 0.862;
      ctx.fillText(labels[d], C + Math.cos(a) * rr, C + Math.sin(a) * rr);
    });
    ctx.font = '500 19px Vazirmatn, Tahoma, sans-serif';
    ctx.fillStyle = CV.muted;
    ctx.fillText('شمال', C, C - R * 0.73);
    ctx.fillText('جنوب', C, C + R * 0.73);
    ctx.fillText('شرق', C + R * 0.73, C);
    ctx.fillText('غرب', C - R * 0.73, C);

    // recorded sectors
    const inner = R * 0.67, outer = R * 0.905;
    const gap = 1.6;
    for (let i = 0; i < BINS; i++) {
      const b = state.bins[i];
      const a0 = rad(i * BIN_DEG - 90 + gap), a1 = rad((i + 1) * BIN_DEG - 90 - gap);
      ctx.beginPath();
      ctx.arc(C, C, outer, a0, a1);
      ctx.arc(C, C, inner, a1, a0, true);
      ctx.closePath();
      if (b.n > 0) {
        ctx.globalAlpha = 0.82;
        ctx.fillStyle = rsrpColor(b.rsrp / b.n);
        ctx.fill();
        ctx.globalAlpha = 1;
        ctx.fillStyle = CV['sector-ink'];
        const dots = Math.min(b.n, 8), mid = (a0 + a1) / 2;
        for (let k = 0; k < dots; k++) {
          const rr = inner + (outer - inner) * ((k + 0.5) / 8);
          ctx.beginPath(); ctx.arc(C + Math.cos(mid) * rr, C + Math.sin(mid) * rr, 4, 0, Math.PI * 2); ctx.fill();
        }
      } else {
        ctx.fillStyle = CV.empty;
        ctx.fill();
      }
    }

    // best sector marker
    const bb = bestBin();
    if (bb && bb.n >= 1) {
      const a = rad(bb.idx * BIN_DEG + BIN_DEG / 2 - 90), r = R * 0.975;
      ctx.save();
      ctx.translate(C + Math.cos(a) * r, C + Math.sin(a) * r);
      ctx.rotate(a + Math.PI / 2);
      ctx.fillStyle = p.best;
      ctx.beginPath(); ctx.moveTo(0, -26); ctx.lineTo(19, 17); ctx.lineTo(0, 8); ctx.lineTo(-19, 17); ctx.closePath(); ctx.fill();
      ctx.restore();
    }

    // current heading beam
    const ha = rad(state.heading - 90);
    const beam = ctx.createLinearGradient(C, C, C + Math.cos(ha) * R * 0.92, C + Math.sin(ha) * R * 0.92);
    beam.addColorStop(0, hexA(p.primary, 0.34)); beam.addColorStop(1, hexA(p.primary, 0));
    ctx.save();
    ctx.beginPath(); ctx.moveTo(C, C);
    ctx.arc(C, C, R * 0.92, ha - rad(13), ha + rad(13)); ctx.closePath();
    ctx.fillStyle = beam; ctx.fill();
    ctx.restore();

    // heading line
    ctx.strokeStyle = hexA(p.primary, 0.9); ctx.lineWidth = 4; ctx.setLineDash([13, 10]);
    ctx.beginPath();
    ctx.moveTo(C + Math.cos(ha) * R * 0.27, C + Math.sin(ha) * R * 0.27);
    ctx.lineTo(C + Math.cos(ha) * R * 0.96, C + Math.sin(ha) * R * 0.96);
    ctx.stroke(); ctx.setLineDash([]);

    // modem icon (top view, front faces current heading)
    ctx.save();
    ctx.translate(C, C); ctx.rotate(ha + Math.PI / 2);
    const bw = 190, bh = 122;
    ctx.shadowColor = 'rgba(0,0,0,.35)'; ctx.shadowBlur = 28; ctx.shadowOffsetY = 10;
    roundRect(ctx, -bw / 2, -bh / 2, bw, bh, 28);
    const bg = ctx.createLinearGradient(0, -bh / 2, 0, bh / 2);
    bg.addColorStop(0, CV.modem1); bg.addColorStop(1, CV.modem2);
    ctx.fillStyle = bg; ctx.fill();
    ctx.shadowColor = 'transparent'; ctx.shadowBlur = 0; ctx.shadowOffsetY = 0;
    ctx.strokeStyle = CV['modem-stroke']; ctx.lineWidth = 3.2; ctx.stroke();
    // front arrow
    ctx.fillStyle = p.primary;
    ctx.beginPath(); ctx.moveTo(0, -bh / 2 - 38); ctx.lineTo(26, -bh / 2 - 8); ctx.lineTo(-26, -bh / 2 - 8); ctx.closePath(); ctx.fill();
    // LEDs
    ctx.fillStyle = p.excellent; ctx.beginPath(); ctx.arc(0, -bh / 2 + 18, 8, 0, Math.PI * 2); ctx.fill();
    ctx.fillStyle = CV['modem-text']; ctx.globalAlpha = 0.35;
    ctx.beginPath(); ctx.arc(-30, -bh / 2 + 18, 6, 0, Math.PI * 2); ctx.arc(30, -bh / 2 + 18, 6, 0, Math.PI * 2); ctx.fill();
    ctx.globalAlpha = 1;
    // 5G label
    ctx.fillStyle = CV['modem-text']; ctx.font = '800 48px Vazirmatn, Tahoma, sans-serif'; ctx.textAlign = 'center'; ctx.textBaseline = 'middle';
    ctx.fillText('5G', 0, 16);
    ctx.restore();

    // centre hub
    ctx.fillStyle = CV.hub; ctx.beginPath(); ctx.arc(C, C, 8, 0, Math.PI * 2); ctx.fill();
  }
  function roundRect(ctx, x, y, w, h, r) {
    ctx.beginPath();
    ctx.moveTo(x + r, y);
    ctx.arcTo(x + w, y, x + w, y + h, r);
    ctx.arcTo(x + w, y + h, x, y + h, r);
    ctx.arcTo(x, y + h, x, y, r);
    ctx.arcTo(x, y, x + w, y, r);
    ctx.closePath();
  }
  function dialAngleFromEvent(ev) {
    const cv = $('dial');
    const rect = cv.getBoundingClientRect();
    const x = ev.clientX - rect.left - rect.width / 2;
    const y = ev.clientY - rect.top - rect.height / 2;
    return Math.round(norm360((Math.atan2(y, x) * 180) / Math.PI + 90));
  }

  // ------------------------------------------------------------- live chart
  function drawChart() {
    const cv = $('chart');
    if (!cv) return;
    const rect = cv.getBoundingClientRect();
    if (rect.width < 10 || rect.height < 10) return;
    const dpr = Math.min(window.devicePixelRatio || 1, 2.5);
    const W = rect.width, H = rect.height;
    const pw = Math.round(W * dpr), ph = Math.round(H * dpr);
    if (cv.width !== pw || cv.height !== ph) { cv.width = pw; cv.height = ph; }
    const ctx = cv.getContext('2d');
    ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
    ctx.direction = 'ltr';
    ctx.clearRect(0, 0, W, H);

    const data = state.local.filter((d) => d.ts > state.lastChartReset);
    const now = Date.now();
    const winMs = state.chartRange * 1000;
    const t1 = now;
    const t0 = Math.max(state.lastChartReset || 0, now - winMs);
    const span = Math.max(1000, t1 - t0);
    const padL = 48, padR = 10, top = 4, gap = 20;
    const panelH = (H - top - gap) / 2;
    const x = (t) => padL + clamp((t - t0) / span, 0, 1) * (W - padL - padR);

    function panel(y0, h, title, series, minV, maxV, showTime) {
      // panel background
      ctx.fillStyle = CV.empty;
      roundRect(ctx, padL, y0, W - padL - padR, h, 8); ctx.fill();
      // horizontal grid + y labels
      ctx.font = '11px Vazirmatn, Tahoma, sans-serif';
      ctx.textAlign = 'right'; ctx.textBaseline = 'middle';
      ctx.lineWidth = 1;
      for (let k = 0; k <= 4; k++) {
        const yy = y0 + h * (k / 4);
        ctx.strokeStyle = CV.grid;
        ctx.beginPath(); ctx.moveTo(padL, yy); ctx.lineTo(W - padR, yy); ctx.stroke();
        ctx.fillStyle = CV.muted;
        ctx.fillText(String(Math.round(maxV - (maxV - minV) * (k / 4))), padL - 7, yy);
      }
      // vertical grid
      for (let k = 0; k <= 4; k++) {
        const tt = t0 + span * (k / 4);
        const xx = x(tt);
        ctx.strokeStyle = CV.grid;
        ctx.beginPath(); ctx.moveTo(xx, y0); ctx.lineTo(xx, y0 + h); ctx.stroke();
        if (showTime) {
          ctx.fillStyle = CV.dim;
          ctx.textAlign = 'center'; ctx.textBaseline = 'top';
          const ago = Math.round((t1 - tt) / 1000);
          ctx.fillText(k === 4 ? 'الان' : '-' + ago + 's', clamp(xx, padL + 18, W - padR - 18), y0 + h + 5);
        }
      }
      // title
      ctx.fillStyle = CV.muted; ctx.font = '700 11px Vazirmatn, Tahoma, sans-serif';
      ctx.textAlign = 'left'; ctx.textBaseline = 'top';
      ctx.fillText(title, padL + 8, y0 + 6);

      const yv = (v) => y0 + h - clamp((v - minV) / (maxV - minV), 0, 1) * h;
      let any = false;
      series.forEach((sr) => {
        ctx.strokeStyle = sr.color; ctx.lineWidth = 2.3; ctx.lineJoin = 'round'; ctx.lineCap = 'round';
        ctx.beginPath();
        let started = false;
        for (let i = 0; i < data.length; i++) {
          const v = sr.get(data[i]);
          if (v === null || v === undefined || Number.isNaN(v)) { started = false; continue; }
          any = true;
          const px = x(data[i].ts), py = yv(v);
          if (!started) { ctx.moveTo(px, py); started = true; } else ctx.lineTo(px, py);
        }
        ctx.stroke();
        for (let i = data.length - 1; i >= 0; i--) {
          const v = sr.get(data[i]);
          if (v !== null && v !== undefined && !Number.isNaN(v)) {
            const px = x(data[i].ts), py = yv(v);
            ctx.fillStyle = sr.color; ctx.beginPath(); ctx.arc(px, py, 3.4, 0, Math.PI * 2); ctx.fill();
            ctx.strokeStyle = CV.bg2; ctx.lineWidth = 1.5; ctx.stroke();
            break;
          }
        }
      });
      if (!any) {
        ctx.fillStyle = CV.dim; ctx.font = '12px Vazirmatn, Tahoma, sans-serif';
        ctx.textAlign = 'center'; ctx.textBaseline = 'middle';
        ctx.fillText(data.length ? 'داده‌ای در این بازه نیست' : 'در انتظار داده از مودم…', padL + (W - padL - padR) / 2, y0 + h / 2 + 10);
      }
    }

    const p = P();
    const colors = { nr: CV.nr || p.primary, lte: CV.lte || p.excellent, nrSinr: CV['nr-sinr'] || p.fair, lteSinr: CV['lte-sinr'] || p.pink };
    panel(top, panelH, 'RSRP (dBm)', [
      { color: colors.nr, get: (d) => d.nrRsrp },
      { color: colors.lte, get: (d) => d.lteRsrp }
    ], -125, -65, false);
    panel(top + panelH + gap, panelH, 'SINR (dB)', [
      { color: colors.nrSinr, get: (d) => d.nrSinr },
      { color: colors.lteSinr, get: (d) => d.lteSinr }
    ], -15, 35, true);

    const nrVals = data.map((d) => d.nrRsrp).filter((v) => v !== null && v !== undefined);
    const sinrVals = data.map((d) => d.nrSinr).filter((v) => v !== null && v !== undefined);
    $('stMaxNr').textContent = nrVals.length ? fmt(Math.max(...nrVals), 0) + ' dBm' : '—';
    $('stAvgNr').textContent = nrVals.length ? fmt(avg(nrVals), 0) + ' dBm' : '—';
    $('stMaxSinr').textContent = sinrVals.length ? fmt(Math.max(...sinrVals), 0) + ' dB' : '—';
    $('stCount').textContent = String(data.length);
  }

  // ------------------------------------------------------------- towers
  function drawTowers() {
    const cv = $('towers');
    if (!cv) return;
    const ctx = cv.getContext('2d');
    ctx.direction = 'ltr';
    const W = cv.width, C = W / 2, R = C - 72;
    const p = P();
    ctx.clearRect(0, 0, W, W);

    const g = ctx.createRadialGradient(C, C, R * 0.08, C, C, R);
    g.addColorStop(0, CV.bg1); g.addColorStop(1, CV.bg2);
    ctx.fillStyle = g;
    ctx.beginPath(); ctx.arc(C, C, R, 0, Math.PI * 2); ctx.fill();

    ctx.strokeStyle = CV.ring; ctx.lineWidth = 2.5;
    [1, 0.66, 0.33].forEach((k) => { ctx.beginPath(); ctx.arc(C, C, R * k, 0, Math.PI * 2); ctx.stroke(); });
    ctx.fillStyle = CV.muted; ctx.font = '600 20px Vazirmatn, Tahoma, sans-serif'; ctx.textAlign = 'center'; ctx.textBaseline = 'middle';
    ctx.fillText('-100', C, C - R + 22);
    ctx.fillText('-90', C, C - R * 0.66);
    ctx.fillText('-80', C, C - R * 0.33);

    for (let d = 0; d < 360; d += 45) {
      const a = rad(d - 90);
      ctx.strokeStyle = CV.muted; ctx.globalAlpha = 0.55; ctx.lineWidth = 2.5;
      ctx.beginPath(); ctx.moveTo(C + Math.cos(a) * R * 0.97, C + Math.sin(a) * R * 0.97); ctx.lineTo(C + Math.cos(a) * R, C + Math.sin(a) * R); ctx.stroke();
      ctx.globalAlpha = 1;
      ctx.fillStyle = CV.muted; ctx.font = '700 21px Vazirmatn, Tahoma, sans-serif';
      ctx.fillText(d + '°', C + Math.cos(a) * (R + 30), C + Math.sin(a) * (R + 30));
    }
    ctx.fillStyle = CV.dim; ctx.font = '500 18px Vazirmatn, Tahoma, sans-serif';
    ctx.fillText('مرکز = سیگنال قوی‌تر', C, C + 30);
    ctx.fillText('لبه = ضعیف‌تر', C, C + 54);

    const cols = [p.primary, p.excellent, p.fair, p.pink, p.accent, p.teal, p.orange, p.poor, p.primary, p.accent];
    const pcis = Object.keys(state.pci).map(Number).filter((n) => Number.isFinite(n));
    const rows = [];
    pcis.forEach((pci, ci) => {
      const pdata = state.pci[pci];
      const col = cols[ci % cols.length];
      const hasSignal = pdata.rsrpN > 0 && pdata.bestRsrp > -999;
      const angle = (pdata.bestAngle !== null && pdata.bestAngle !== undefined) ? pdata.bestAngle : mostFrequentAngle(pdata.angles);
      if (angle !== null && angle !== undefined) {
        const a = rad(angle - 90);
        if (hasSignal) {
          const k = clamp(1 - ((-pdata.bestRsrp) - 60) / 60, 0.18, 0.95) * 0.94;
          const px = C + Math.cos(a) * R * k, py = C + Math.sin(a) * R * k;
          ctx.strokeStyle = hexA(col, 0.4); ctx.lineWidth = 2.5;
          ctx.beginPath(); ctx.moveTo(C, C); ctx.lineTo(px, py); ctx.stroke();
          const rad0 = pdata.serving ? 13 : 9;
          ctx.fillStyle = col; ctx.shadowColor = col; ctx.shadowBlur = 16;
          ctx.beginPath(); ctx.arc(px, py, rad0, 0, Math.PI * 2); ctx.fill();
          ctx.shadowBlur = 0;
          ctx.strokeStyle = CV.modem1; ctx.lineWidth = 2.5;
          ctx.beginPath(); ctx.arc(px, py, rad0, 0, Math.PI * 2); ctx.stroke();
          ctx.fillStyle = CV.text; ctx.font = '700 21px Vazirmatn, Tahoma, sans-serif';
          ctx.textAlign = px >= C ? 'left' : 'right'; ctx.textBaseline = 'middle';
          const lx = px + (px >= C ? 18 : -18), ly = py - 13;
          ctx.fillText('PCI ' + pci, lx, ly);
          ctx.fillStyle = CV.muted; ctx.font = '500 18px Vazirmatn, Tahoma, sans-serif';
          ctx.fillText(fmt(pdata.bestRsrp, 0) + ' dBm @ ' + angle + '°', lx, ly + 23);
        } else {
          const px = C + Math.cos(a) * R * 0.9, py = C + Math.sin(a) * R * 0.9;
          ctx.strokeStyle = col; ctx.setLineDash([6, 6]); ctx.lineWidth = 3;
          ctx.beginPath(); ctx.arc(px, py, 9, 0, Math.PI * 2); ctx.stroke(); ctx.setLineDash([]);
          ctx.fillStyle = CV.muted; ctx.font = '600 18px Vazirmatn, Tahoma, sans-serif';
          ctx.textAlign = px >= C ? 'left' : 'right'; ctx.textBaseline = 'middle';
          ctx.fillText('PCI ' + pci + ' (همسایه)', px + (px >= C ? 16 : -16), py);
        }
      }
      rows.push({ pci, p: pdata, col, angle, hasSignal });
    });

    ctx.fillStyle = CV.text; ctx.beginPath(); ctx.arc(C, C, 8, 0, Math.PI * 2); ctx.fill();

    const tb = $('towerRows');
    if (!rows.length) {
      tb.innerHTML = '<tr><td colspan="5" class="empty">با چرخاندن مودم، سلول‌ها و جهت آن‌ها اینجا نقشه می‌شود…</td></tr>';
      return;
    }
    rows.sort((a, b) => b.p.bestRsrp - a.p.bestRsrp);
    tb.innerHTML = rows.map((r) => {
      const role = r.p.serving ? '<span class="tag srv">سرویس‌دهنده</span>' : '<span class="tag nei">همسایه</span>';
      const sig = r.p.rsrpN > 0 ? '<span style="color:' + rsrpColor(r.p.bestRsrp) + '">' + fmt(r.p.bestRsrp, 0) + ' dBm</span>' : '—';
      return '<tr><td class="num" style="color:' + r.col + ';font-weight:700">' + r.pci + '</td><td>' + role + '</td><td class="num">' + sig + '</td><td class="num">' + (r.angle !== null && r.angle !== undefined ? r.angle + '°' : '—') + '</td><td class="num">' + r.p.n + '</td></tr>';
    }).join('');
  }

  // ------------------------------------------------------------- places
  async function loadPlaces() {
    try {
      const j = await api('/api/places');
      state.places = Array.isArray(j.places) ? j.places : [];
    } catch (e) { state.places = []; }
    renderPlaces();
  }
  function renderPlaces() {
    const tb = $('placeRows');
    if (!state.places.length) {
      tb.innerHTML = '<tr><td colspan="8" class="empty">هنوز مکانی ذخیره نشده است. وقتی مودم را جابه‌جا کردی، نام مکان را بنویس و ذخیره کن.</td></tr>';
      return;
    }
    const scores = state.places.map((p) => (p.score === null || p.score === undefined) ? -1 : p.score);
    const maxScore = Math.max(...scores);
    const bestId = (state.places.length > 1 && maxScore >= 0) ? (state.places.find((p) => p.score === maxScore) || {}).id : null;
    const sorted = state.places.slice().sort((a, b) => ((b.score ?? -1) - (a.score ?? -1)));
    tb.innerHTML = sorted.map((p) => {
      const best = p.id === bestId;
      const pair = (a, b) => (a === null || a === undefined) && (b === null || b === undefined) ? '—' : fmt(a, 0) + ' / ' + fmt(b, 0);
      return '<tr class="' + (best ? 'best' : '') + '">'
        + '<td style="font-weight:700">' + esc(p.name) + (best ? ' 🏆' : '') + '</td>'
        + '<td class="num">' + pair(p.nrBest, p.nrAvg) + '</td>'
        + '<td class="num">' + fmt(p.nrSinr, 0) + '</td>'
        + '<td class="num">' + fmt(p.lteRsrp, 0) + '</td>'
        + '<td class="num" style="font-weight:700;color:' + scoreColor(p.score) + '">' + (p.score === null || p.score === undefined ? '—' : p.score) + '</td>'
        + '<td class="num">' + (p.bestAngle !== null && p.bestAngle !== undefined ? Math.round(p.bestAngle) + '°' : '—') + '</td>'
        + '<td class="num" style="color:var(--muted)">' + fmtDateTime(p.ts) + '</td>'
        + '<td><button class="btn-del" data-del="' + esc(p.id) + '" type="button">حذف</button></td>'
        + '</tr>';
    }).join('');
    $$('[data-del]', tb).forEach((btn) => {
      btn.addEventListener('click', async () => {
        btn.disabled = true;
        try {
          const j = await postJson('/api/places/delete', { id: btn.dataset.del });
          state.places = Array.isArray(j.places) ? j.places : [];
          renderPlaces();
          toast('مکان حذف شد');
        } catch (e) { btn.disabled = false; toast('خطا در حذف مکان'); }
      });
    });
  }
  async function savePlace() {
    const input = $('placeName');
    const name = input.value.trim();
    if (!name) { toast('یک نام برای مکان بنویس'); input.focus(); return; }
    if (!state.latest) { toast('هنوز داده‌ای از مودم نرسیده است؛ چند لحظه صبر کن'); return; }
    const q = currentQuality(state.latest);
    if (q.rsrp === null || q.rsrp === undefined) { toast('سیگنال قابل ثبت نیست؛ اتصال مودم را بررسی کن'); return; }
    const recent = state.local.slice(-10);
    const nrVals = recent.map((d) => d.nrRsrp).filter((v) => v !== null && v !== undefined);
    const sinrVals = recent.map((d) => d.nrSinr).filter((v) => v !== null && v !== undefined);
    const lteVals = recent.map((d) => d.lteRsrp).filter((v) => v !== null && v !== undefined);
    const bb = bestBin();
    const payload = {
      name,
      nrBest: nrVals.length ? Math.max(...nrVals) : null,
      nrAvg: nrVals.length ? round1(avg(nrVals)) : null,
      nrSinr: sinrVals.length ? round1(avg(sinrVals)) : null,
      lteRsrp: lteVals.length ? round1(avg(lteVals)) : null,
      score: scoreOf(q.rsrp, q.sinr),
      bestAngle: bb ? Math.round(bb.idx * BIN_DEG + BIN_DEG / 2) : null,
      nrBand: (state.latest.endc && state.latest.nr) ? (state.latest.nr.band || null) : null,
      lteBand: (state.latest.lte && state.latest.lte.band !== null && state.latest.lte.band !== undefined) ? state.latest.lte.band : null
    };
    const btn = $('btnSavePlace');
    setBtnLoading(btn, true, 'در حال ذخیره…');
    try {
      const j = await postJson('/api/places', payload);
      state.places = Array.isArray(j.places) ? j.places : [];
      renderPlaces();
      input.value = '';
      toast('مکان «' + name + '» ذخیره شد');
    } catch (e) {
      toast('خطا در ذخیره‌سازی: ' + errText(e));
    } finally {
      setBtnLoading(btn, false);
    }
  }
  function exportData() {
    const data = {
      app: 'Signal Finder',
      version: (state.info && state.info.version) || '',
      exportedAt: new Date().toISOString(),
      device: state.live && state.live.device ? state.live.device : null,
      places: state.places,
      cells: state.pci,
      directions: state.bins.map((b, i) => ({ angle: i * BIN_DEG + BIN_DEG / 2, samples: b.n, avgRsrp: b.n ? round1(b.rsrp / b.n) : null, avgSinr: b.n ? round1(b.sinr / b.n) : null, maxRsrp: b.n ? b.maxRsrp : null }))
    };
    try {
      const blob = new Blob([JSON.stringify(data, null, 2)], { type: 'application/json' });
      const url = URL.createObjectURL(blob);
      const a = document.createElement('a');
      const d = new Date();
      const stamp = d.getFullYear() + String(d.getMonth() + 1).padStart(2, '0') + String(d.getDate()).padStart(2, '0');
      a.href = url; a.download = 'signal-finder-' + stamp + '.json';
      document.body.appendChild(a); a.click(); a.remove();
      setTimeout(() => URL.revokeObjectURL(url), 1500);
      toast('فایل خروجی JSON دانلود شد');
    } catch (e) { toast('خروجی گرفتن ممکن نشد'); }
  }

  // ------------------------------------------------------------- settings form
  async function submitSettings(ev) {
    ev.preventDefault();
    const host = $('setHost').value.trim();
    const password = $('setPassword').value;
    const username = $('setUsername').value.trim() || 'admin';
    const intervalMs = Number($('setInterval').value) || 500;
    const res = $('setResult');
    res.className = 'alert hidden'; res.innerHTML = '';
    if (!host) { res.className = 'alert error'; res.innerHTML = '<svg class="ico"><use href="#i-alert"/></svg><div><b>آدرس مودم را وارد کن</b><span>نمونه: 192.168.8.1</span></div>'; $('setHost').focus(); return; }
    const payload = { host, username, intervalMs };
    if (password) payload.password = password;
    // Disable the inputs while testing so the form stays consistent.
    const btn = $('btnSaveSettings');
    setBtnLoading(btn, true, 'در حال تست اتصال…');
    try {
      const j = await postJson('/api/setup/connect', payload);
      res.className = 'alert success';
      res.innerHTML = '<svg class="ico"><use href="#i-check"/></svg><div><b>اتصال ذخیره و آزمایش شد</b><span>مودم: ' + esc((j.device && j.device.deviceName) || j.host) + ' · روش ورود: ' + esc(protocolLabel(j.protocol)) + '</span></div>';
      $('setPassword').value = '';
      toast('تنظیمات ذخیره شد');
      await afterConfigChanged();
    } catch (e) {
      res.className = 'alert error';
      res.innerHTML = '<svg class="ico"><use href="#i-alert"/></svg><div><b>اتصال برقرار نشد</b><span>' + esc(errText(e)) + '</span></div>';
    } finally {
      setBtnLoading(btn, false);
    }
  }
  async function afterConfigChanged() {
    state.lastTs = 0;
    state.local = [];
    state.latest = null;
    state.lastChartReset = 0;
    state.chartDirty = true;
    await refreshInfo();
    await pollLive();
    startSSE();
    if (state.page === 'dashboard') drawChart();
  }

  // ------------------------------------------------------------- QR modal
  function openQr() {
    const url = state.info && state.info.lanUrl;
    $('qrModal').classList.remove('hidden');
    state.modalOpen = 'qr';
    if (url) {
      $('qrUnavailable').classList.add('hidden');
      $('qrModalUrl').textContent = url;
      renderQr($('qrModalBox'), url);
    } else {
      $('qrUnavailable').classList.remove('hidden');
      $('qrModalUrl').textContent = '—';
      $('qrModalBox').innerHTML = '';
    }
  }
  function closeQr() {
    $('qrModal').classList.add('hidden');
    if (state.modalOpen === 'qr') state.modalOpen = null;
  }
  async function copyText(text, okMsg) {
    if (!text || text === '—') { toast('لینکی برای کپی وجود ندارد'); return; }
    try {
      if (navigator.clipboard && window.isSecureContext) {
        await navigator.clipboard.writeText(text);
      } else {
        const ta = document.createElement('textarea');
        ta.value = text; ta.setAttribute('readonly', ''); ta.style.position = 'fixed'; ta.style.top = '-1000px'; ta.style.opacity = '0';
        document.body.appendChild(ta); ta.select(); ta.setSelectionRange(0, text.length);
        const ok = document.execCommand('copy');
        ta.remove();
        if (!ok) throw new Error('copy failed');
      }
      toast(okMsg || 'لینک کپی شد');
    } catch (e) {
      toast('کپی خودکار ممکن نشد؛ لینک را دستی انتخاب و کپی کن');
    }
  }

  // ------------------------------------------------------------- setup wizard
  const WIZ = state.wizard;
  function hideSetupError() { const el = $('setupError'); el.className = 'alert error hidden'; el.innerHTML = ''; }
  function showSetupError(e) {
    const el = $('setupError');
    el.className = 'alert error';
    el.innerHTML = '<svg class="ico"><use href="#i-alert"/></svg><div><b>اتصال برقرار نشد</b><span>' + esc(errText(e)) + '</span></div>';
  }
  function hideProbeHint() { const el = $('probeHint'); el.className = 'alert hidden'; el.innerHTML = ''; }
  function showProbeHint(kind, text) {
    const el = $('probeHint');
    el.className = 'alert ' + (kind || 'info');
    el.innerHTML = '<svg class="ico"><use href="#i-' + (kind === 'error' || kind === 'warn' ? 'alert' : 'info') + '"/></svg><div><span>' + esc(text) + '</span></div>';
  }
  function selectedHostString(c) {
    if (!c) return '';
    return c.host + ((c.port && c.port !== 80) ? ':' + c.port : '');
  }
  function openWizard(opts = {}) {
    WIZ.hasConfig = !!opts.hasConfig || !!(state.info && state.info.configured);
    WIZ.step = 1; WIZ.candidates = []; WIZ.selected = null; WIZ.probing = false; WIZ.connecting = false; WIZ.probed = false; WIZ.lastResult = null;
    $('wizardClose').classList.toggle('hidden', !WIZ.hasConfig);
    $('wizPassword').type = 'password'; $('wizPassword').value = ''; $('wizPassword').disabled = false;
    $('wizPwToggle').querySelector('use').setAttribute('href', '#i-eye');
    $('wizUsername').value = 'admin'; $('wizUsername').disabled = false;
    const iv = state.info && state.info.pollIntervalMs;
    $('wizInterval').value = (iv && $$('#wizInterval option').some((o) => Number(o.value) === Number(iv))) ? String(iv) : '500';
    $('manualHost').value = '';
    $('probeList').innerHTML = '';
    $('probeStatus').innerHTML = '';
    hideProbeHint(); hideSetupError();
    $('btnManualProbe').disabled = false;
    $('wizNext2').disabled = true;
    setWizardStep(1);
    $('wizard').classList.remove('hidden');
    state.modalOpen = 'wizard';
    document.body.style.overflow = 'hidden';
  }
  function closeWizard() {
    $('wizard').classList.add('hidden');
    if (state.modalOpen === 'wizard') state.modalOpen = null;
    document.body.style.overflow = '';
  }
  function setWizardStep(n) {
    WIZ.step = n;
    $$('.wstep').forEach((el) => el.classList.toggle('hidden', Number(el.dataset.wstep) !== n));
    $$('#wizardStepper li').forEach((li) => {
      const s = Number(li.dataset.s);
      const done = n === 4 || s < n;
      li.classList.toggle('active', n <= 3 && s === n);
      li.classList.toggle('done', done);
      li.querySelector('.n').textContent = done ? '✓' : ['۱', '۲', '۳'][s - 1];
    });
    if (n === 2 && !WIZ.probed && !WIZ.probing) runProbe();
    if (n === 3) {
      $('wizSelectedHost').textContent = selectedHostString(WIZ.selected) || '—';
      hideSetupError();
      setTimeout(() => { try { $('wizPassword').focus(); } catch (e) { /* ignore */ } }, 80);
    }
    $('wizard').scrollTop = 0;
  }
  async function runProbe(manualHost) {
    if (WIZ.probing) return;
    WIZ.probing = true;
    hideProbeHint();
    const isManual = typeof manualHost === 'string' && manualHost.trim() !== '';
    const status = $('probeStatus'), list = $('probeList');
    status.innerHTML = '<span class="spinner"></span><span>' + (isManual ? 'در حال بررسی آدرس…' : 'در حال جستجوی مودم‌های هواوی روی شبکه…') + '</span>';
    if (!isManual) list.innerHTML = '';
    $('wizNext2').disabled = true;
    $('btnManualProbe').disabled = true;
    let failed = null, autoStatus = '';
    try {
      const j = await postJson('/api/setup/probe', isManual ? { host: manualHost.trim() } : {});
      const cands = Array.isArray(j.candidates) ? j.candidates : [];
      WIZ.candidates = cands;
      if (isManual) {
        WIZ.selected = (cands[0] && cands[0].reachable) ? cands[0] : null;
        WIZ.probed = true;
        if (cands[0] && !cands[0].reachable) {
          showProbeHint('error', 'به این آدرس دسترسی پیدا نشد. مطمئن شو مودم روشن است و کامپیوتر به شبکه مودم وصل است.');
        } else if (cands[0] && !cands[0].huawei) {
          showProbeHint('warn', 'این دستگاه به عنوان مودم هواوی شناسایی نشد. اگر مطمئنی مودم هواوی است، می‌توانی ادامه بدهی و رمز را امتحان کنی.');
        }
      } else {
        WIZ.probed = true;
        const firstHuawei = cands.find((c) => c.huawei && c.reachable);
        WIZ.selected = firstHuawei || null;
      }
    } catch (e) {
      failed = e;
      if (!isManual) { WIZ.candidates = []; WIZ.selected = null; }
      WIZ.probed = true;
    } finally {
      WIZ.probing = false;
      $('btnManualProbe').disabled = false;
    }
    status.innerHTML = '';
    if (failed) {
      if (isManual) $('probeList').innerHTML = '';
      showProbeHint('error', errText(failed));
      $('wizNext2').disabled = true;
      return;
    }
    if (!WIZ.candidates.length) {
      $('probeList').innerHTML = '<div class="alert warn"><svg class="ico"><use href="#i-alert"/></svg><div><b>مودم هواوی پیدا نشد</b><span>مطمئن شو کامپیوتر به وای‌فای یا کابل LAN مودم وصل است. می‌توانی آدرس مودم را دستی وارد کنی (مثلاً <code dir="ltr">192.168.8.1</code>).</span></div></div><button type="button" class="btn ghost sm" id="btnReprobe2" style="margin-top:8px">جستجوی دوباره</button>';
      $('wizNext2').disabled = true;
      const rb = $('btnReprobe2'); if (rb) rb.addEventListener('click', () => runProbe());
      return;
    }
    renderProbeList();
  }
  function renderProbeList() {
    const list = $('probeList');
    list.innerHTML = WIZ.candidates.map((c, i) => {
      const selected = !!(WIZ.selected && WIZ.selected.host === c.host && WIZ.selected.port === c.port);
      const url = selectedHostString(c);
      const tag = c.huawei ? '<span class="badge success">Huawei HiLink</span>' : '<span class="badge">دستگاه ناشناخته</span>';
      const lat = (c.reachable && c.latencyMs) ? '<span class="badge num">' + Math.round(c.latencyMs) + ' ms</span>' : '';
      const desc = c.huawei ? 'مودم هواوی شناسایی شد — آماده اتصال' : (c.reachable ? (c.error || 'پاسخ داد، اما شبیه مودم هواوی نیست') : (c.error || 'در دسترس نیست'));
      return '<button type="button" class="probe-item ' + (c.huawei ? 'huawei' : '') + (selected ? ' selected' : '') + '" data-idx="' + i + '"' + (!c.reachable ? ' disabled' : '') + '>'
        + '<span class="radio"></span>'
        + '<span class="pi-ico"><svg class="ico"><use href="#i-' + (c.huawei ? 'device' : 'search') + '"/></svg></span>'
        + '<span class="pi-main"><b>' + esc(url) + '</b><small>' + esc(desc) + '</small></span>'
        + '<span class="pi-tags">' + tag + lat + '</span></button>';
    }).join('') + '<button type="button" class="btn ghost sm" id="btnReprobe" style="align-self:flex-start">' + '<svg class="ico"><use href="#i-refresh"/></svg> جستجوی دوباره</button>';
    $$('.probe-item', list).forEach((btn) => {
      btn.addEventListener('click', () => {
        const c = WIZ.candidates[Number(btn.dataset.idx)];
        if (!c || !c.reachable) return;
        WIZ.selected = c;
        hideProbeHint();
        renderProbeList();
        if (!c.huawei) showProbeHint('warn', 'این دستگاه به عنوان مودم هواوی شناسایی نشد. اگر مطمئنی مودم هواوی است، می‌توانی ادامه بدهی و رمز را امتحان کنی.');
      });
    });
    const rb = $('btnReprobe');
    if (rb) rb.addEventListener('click', () => runProbe());
    $('wizNext2').disabled = !WIZ.selected;
  }
  async function wizardConnect(ev) {
    if (ev) ev.preventDefault();
    if (WIZ.connecting) return;
    const password = $('wizPassword').value;
    if (!password) { showSetupError({ code: 'password_required' }); $('wizPassword').focus(); return; }
    if (!WIZ.selected) { setWizardStep(2); return; }
    WIZ.connecting = true;
    hideSetupError();
    const btn = $('wizConnectBtn'), back = $('wizBack3');
    setBtnLoading(btn, true, 'در حال تست اتصال…');
    back.disabled = true; $('wizPassword').disabled = true; $('wizUsername').disabled = true; $('wizInterval').disabled = true;
    const payload = {
      host: selectedHostString(WIZ.selected),
      password,
      username: $('wizUsername').value.trim() || 'admin',
      intervalMs: Number($('wizInterval').value) || 500
    };
    try {
      const j = await postJson('/api/setup/connect', payload);
      WIZ.lastResult = j;
      WIZ.hasConfig = true;
      // Success summary
      $('sucDevice').textContent = (j.device && j.device.deviceName) ? j.device.deviceName : (j.host || payload.host);
      $('sucProto').textContent = protocolLabel(j.protocol);
      const smp = j.sample || {};
      const nr = (smp.endc && smp.nr) ? smp.nr.rsrp : null;
      const lte = smp.lte ? smp.lte.rsrp : null;
      $('sucNr').textContent = (nr !== null && nr !== undefined) ? fmt(nr, 0) + ' dBm' : 'در دسترس نیست';
      setColor($('sucNr'), (nr !== null && nr !== undefined) ? rsrpColor(nr) : '');
      $('sucLte').textContent = (lte !== null && lte !== undefined) ? fmt(lte, 0) + ' dBm' : '—';
      setColor($('sucLte'), (lte !== null && lte !== undefined) ? rsrpColor(lte) : '');
      const nrActive = !!(smp.endc && smp.nr && smp.nr.rsrp !== null && smp.nr.rsrp !== undefined);
      $('sucNet').textContent = nrActive ? '5G NSA' : (smp.conn === '901' ? 'LTE (4G)' : 'نامشخص');
      // Fresh client state for the new modem/config
      state.lastTs = 0; state.local = []; state.latest = null; state.live = null; state.lastChartReset = 0; state.chartDirty = true;
      resetDialState();
      await refreshInfo();
      await pollLive();
      startSSE();
      $('wizardClose').classList.remove('hidden');
      setWizardStep(4);
      toast('مودم با موفقیت متصل شد');
    } catch (e) {
      showSetupError(e);
    } finally {
      WIZ.connecting = false;
      back.disabled = false; $('wizPassword').disabled = false; $('wizUsername').disabled = false; $('wizInterval').disabled = false;
      setBtnLoading(btn, false);
    }
  }

  // ------------------------------------------------------------- event binding
  function bindEvents() {
    // nav
    $$('.nav-item, .bn-item').forEach((b) => b.addEventListener('click', () => setPage(b.dataset.page)));
    window.addEventListener('hashchange', () => {
      const p = pageFromHash();
      if (p && p !== state.page) setPage(p, true);
    });

    // topbar
    $('btnTheme').addEventListener('click', () => applyTheme(state.theme === 'light' ? 'dark' : 'light'));
    $('btnBeep').addEventListener('click', () => {
      state.beep = !state.beep;
      safeSet('sf.beep', state.beep ? '1' : '0');
      if (state.beep) { ensureAudio(); toast('بیپ صوتی روشن شد؛ با قوی‌تر شدن سیگنال صدا تندتر می‌شود'); }
      else toast('بیپ صوتی خاموش شد');
      updateBeepBtn();
    });
    $('btnShare').addEventListener('click', openQr);
    $('btnSettings').addEventListener('click', focusSettings);
    $('btnOfflineFix').addEventListener('click', focusSettings);
    $('btnDismissWarn').addEventListener('click', () => { state.warnDismissedUntil = Date.now() + 120000; renderNotices(); });

    // direction finder
    const dial = $('dial');
    let dragging = false;
    dial.addEventListener('pointerdown', (ev) => {
      dragging = true;
      try { dial.setPointerCapture(ev.pointerId); } catch (e) { /* ignore */ }
      setHeading(dialAngleFromEvent(ev));
      ev.preventDefault();
    });
    dial.addEventListener('pointermove', (ev) => { if (dragging) { setHeading(dialAngleFromEvent(ev)); ev.preventDefault(); } });
    const endDrag = () => { dragging = false; };
    dial.addEventListener('pointerup', endDrag);
    dial.addEventListener('pointercancel', endDrag);
    dial.addEventListener('lostpointercapture', endDrag);
    $('headingInput').addEventListener('change', (ev) => setHeading(Number(ev.target.value) || 0));
    $('headingInput').addEventListener('keydown', (ev) => { if (ev.key === 'Enter') { ev.preventDefault(); ev.target.blur(); setHeading(Number(ev.target.value) || 0); } });
    $('btnM15').addEventListener('click', () => setHeading(state.heading - 15));
    $('btnP15').addEventListener('click', () => setHeading(state.heading + 15));
    $('btnP45').addEventListener('click', () => setHeading(state.heading + 45));
    $('btnScan').addEventListener('click', () => { if (state.scan && state.scan.active) stopScan(); else startScan(); });
    $('btnScanNext').addEventListener('click', () => { if (state.scan && state.scan.active) { if (state.scan.idx + 1 < BINS) gotoScanStep(state.scan.idx + 1); else finishScan(); } });
    $('btnScanStop').addEventListener('click', () => stopScan());
    $('btnResetBins').addEventListener('click', () => {
      state.bins = emptyBins();
      $('scanProg').style.width = '0%';
      hideScanResult();
      updateBinInfo();
      state.dialDirty = true;
      if (state.page === 'direction') drawDial();
      toast('اندازه‌گیری‌های جهت‌یاب پاک شد');
    });

    // dashboard chart controls
    $$('#chartRange button').forEach((b) => b.addEventListener('click', () => {
      state.chartRange = Number(b.dataset.range) || 90;
      $$('#chartRange button').forEach((x) => x.classList.toggle('active', x === b));
      drawChart();
    }));
    $('btnResetChart').addEventListener('click', () => { state.lastChartReset = Date.now(); drawChart(); toast('نمودار از این لحظه دوباره شروع می‌شود'); });

    // towers & places
    $('btnResetTowers').addEventListener('click', () => { state.pci = {}; state.towersDirty = true; drawTowers(); toast('نقشه دکل‌ها پاک شد'); });
    $('btnSavePlace').addEventListener('click', savePlace);
    $('placeName').addEventListener('keydown', (ev) => { if (ev.key === 'Enter') { ev.preventDefault(); savePlace(); } });
    $('btnExport').addEventListener('click', exportData);

    // QR modal
    $('btnQrClose').addEventListener('click', closeQr);
    $('btnQrCopy').addEventListener('click', () => copyText(state.info && state.info.lanUrl, 'لینک موبایل کپی شد'));
    $('btnCopyUrl').addEventListener('click', () => copyText(state.info && state.info.lanUrl, 'لینک موبایل کپی شد'));
    $('qrModal').addEventListener('click', (ev) => { if (ev.target === $('qrModal')) closeQr(); });

    // settings
    $('settingsForm').addEventListener('submit', submitSettings);
    $('setPwToggle').addEventListener('click', () => togglePassword('setPassword', 'setPwToggle'));
    $('wizPwToggle').addEventListener('click', () => togglePassword('wizPassword', 'wizPwToggle'));

    // wizard
    $('wizNext1').addEventListener('click', () => setWizardStep(2));
    $('wizBack2').addEventListener('click', () => setWizardStep(1));
    $('wizNext2').addEventListener('click', () => { if (WIZ.selected) setWizardStep(3); });
    $('wizBack3').addEventListener('click', () => setWizardStep(2));
    $('wizForm').addEventListener('submit', wizardConnect);
    $('btnManualProbe').addEventListener('click', () => {
      const host = $('manualHost').value.trim();
      if (!host) { showProbeHint('error', 'آدرس مودم را وارد کن؛ مثلاً 192.168.8.1'); $('manualHost').focus(); return; }
      runProbe(host);
    });
    $('manualHost').addEventListener('keydown', (ev) => { if (ev.key === 'Enter') { ev.preventDefault(); $('btnManualProbe').click(); } });
    $('wizardClose').addEventListener('click', closeWizard);
    $('wizEnter').addEventListener('click', () => {
      closeWizard();
      if (state.page !== 'dashboard') setPage('dashboard');
      refreshInfo(); pollLive();
      toast('خوش آمدی! سیگنال زنده در حال به‌روزرسانی است');
    });
    $('wizard').addEventListener('click', (ev) => { if (ev.target === $('wizard') && WIZ.hasConfig) closeWizard(); });
    document.addEventListener('keydown', (ev) => {
      if (ev.key !== 'Escape') return;
      if (!$('qrModal').classList.contains('hidden')) closeQr();
      else if (!$('wizard').classList.contains('hidden') && WIZ.hasConfig) closeWizard();
    });

    window.addEventListener('resize', debounce(() => redrawPage(true), 140));
  }
  function togglePassword(inputId, btnId) {
    const inp = $(inputId), btn = $(btnId);
    const show = inp.type === 'password';
    inp.type = show ? 'text' : 'password';
    btn.querySelector('use').setAttribute('href', show ? '#i-eye-off' : '#i-eye');
    btn.setAttribute('aria-label', show ? 'پنهان کردن رمز' : 'نمایش رمز');
  }
  function focusSettings() {
    setPage('device');
    setTimeout(() => {
      const card = $('settingsCard');
      if (card) card.scrollIntoView({ behavior: 'smooth', block: 'start' });
      if (state.info && state.info.clientIsLocal) { try { $('setHost').focus({ preventScroll: true }); } catch (e) { /* ignore */ } }
    }, 80);
  }

  // ------------------------------------------------------------- loops
  function tick() {
    if (state.page === 'dashboard') drawChart();
    if (state.page === 'direction' && state.dialDirty) { drawDial(); state.dialDirty = false; }
    if (state.page === 'cells' && state.towersDirty) { drawTowers(); state.towersDirty = false; }
    // Keep header pills honest if SSE is live but no samples arrive for a while.
    if (state.live && state.live.ok && state.live.lastOkTs) {
      const staleAfter = Math.max(6000, (state.live.intervalMs || 500) * 3 + 1500);
      if (Date.now() - state.live.lastOkTs > staleAfter && !state.serverDown) {
        // Trigger a state refresh; the server decides whether the modem is still healthy.
        pollLive();
      }
    }
  }

  // ------------------------------------------------------------- init
  async function init() {
    state.theme = safeGet('sf.theme') === 'light' ? 'light' : 'dark';
    state.beep = safeGet('sf.beep') === '1';
    refreshCanvasColors();
    applyTheme(state.theme, true);
    updateBeepBtn();
    bindEvents();

    setInterval(pollLive, 1500);
    setInterval(tick, 500);
    setInterval(scanTimerTick, 100);

    try {
      state.info = await api('/api/info');
      applyInfo();
      loadPlaces();
      const initial = pageFromHash() || 'dashboard';
      state.page = initial;
      setPage(initial, true);
      hideSplash();
      await pollLive();
      startSSE();
      if (!state.info.configured) {
        openWizard({ hasConfig: false });
      } else if (new URLSearchParams(location.search).get('setup') === '1') {
        openWizard({ hasConfig: true });
      }
    } catch (e) {
      hideSplash();
      state.serverDown = true;
      renderStatePills();
      renderNotices();
      toast('خطا در اتصال به سرور محلی؛ صفحه را دوباره بارگذاری کن');
    }

    // Register the service worker for offline app-shell / installable PWA support.
    if ('serviceWorker' in navigator && /^https?:$/.test(location.protocol)) {
      window.addEventListener('load', () => {
        navigator.serviceWorker.register('/sw.js').catch(() => { /* optional */ });
      });
    }
  }

  if (document.readyState === 'loading') document.addEventListener('DOMContentLoaded', init);
  else init();
})();
