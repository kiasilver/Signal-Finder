// End-to-end UI test + documentation screenshots using headless Chrome over CDP.
// Dev-only. Usage: node scripts/e2e_ui.mjs [baseUrl] [chromePath]
// Expects the app to be freshly started against scripts/fake_modem.py (empty config dir).
import { spawn, execFileSync } from 'node:child_process';
import http from 'node:http';
import fs from 'node:fs';
import path from 'node:path';
import os from 'node:os';
import { fileURLToPath } from 'node:url';

const HERE = path.dirname(fileURLToPath(import.meta.url));
const ROOT = path.resolve(HERE, '..');
const BASE = (process.argv[2] || 'http://127.0.0.1:8766').replace(/\/$/, '');
const CHROME = process.argv[3] || 'C:/Program Files/Google/Chrome/Application/chrome.exe';
const CDP_PORT = 9335;
const SHOTS = path.join(ROOT, 'docs', 'screenshots');
const FAKE_HOST = '127.0.0.1:8099';
const FAKE_PW = 'admin123';
fs.mkdirSync(SHOTS, { recursive: true });

const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
const profile = path.join(os.tmpdir(), 'sf-e2e-' + Date.now());
const chrome = spawn(CHROME, [
  '--headless=new', '--disable-gpu', '--no-first-run', '--no-default-browser-check',
  '--remote-debugging-port=' + CDP_PORT, '--remote-allow-origins=*',
  '--user-data-dir=' + profile, '--window-size=1500,1150', '--force-device-scale-factor=1',
  '--hide-scrollbars', 'about:blank'
], { stdio: 'ignore' });

const getJson = (url) => new Promise((res, rej) => {
  http.get(url, (r) => { let d = ''; r.on('data', (c) => d += c); r.on('end', () => { try { res(JSON.parse(d)); } catch (e) { rej(e); } }); }).on('error', rej);
});
const putText = (url) => new Promise((res, rej) => {
  const req = http.request(url, { method: 'PUT' }, (r) => { let d = ''; r.on('data', (c) => d += c); r.on('end', () => res(d)); });
  req.on('error', rej); req.end();
});

const problems = [];
const results = [];
function check(name, ok, detail = '') {
  results.push({ name, ok, detail });
  if (!ok) problems.push(name + (detail ? ': ' + detail : ''));
  console.log((ok ? 'PASS ' : 'FAIL ') + name + (detail ? ' — ' + detail : ''));
}

async function main() {
  let ver = null;
  for (let i = 0; i < 80; i++) {
    try { ver = await getJson(`http://127.0.0.1:${CDP_PORT}/json/version`); break; } catch (e) { await sleep(200); }
  }
  if (!ver) throw new Error('CDP not reachable');

  const target = JSON.parse(await putText(`http://127.0.0.1:${CDP_PORT}/json/new?${encodeURIComponent('about:blank')}`));
  const ws = new WebSocket(target.webSocketDebuggerUrl);
  await new Promise((res, rej) => { ws.onopen = res; ws.onerror = () => rej(new Error('ws error')); });
  let seq = 0; const pending = new Map(); const events = [];
  ws.onmessage = (ev) => {
    const m = JSON.parse(ev.data);
    if (m.id && pending.has(m.id)) {
      const p = pending.get(m.id); pending.delete(m.id);
      m.error ? p.rej(new Error(m.error.message)) : p.res(m.result);
    } else if (m.method) events.push(m);
  };
  const send = (method, params = {}) => new Promise((res, rej) => {
    const id = ++seq; pending.set(id, { res, rej });
    ws.send(JSON.stringify({ id, method, params }));
  });
  const evalJs = async (expression) => {
    const r = await send('Runtime.evaluate', { expression, returnByValue: true, awaitPromise: true });
    if (r.exceptionDetails) {
      const ex = r.exceptionDetails;
      throw new Error('JS exception: ' + ((ex.exception && ex.exception.description) || ex.text));
    }
    return r.result ? r.result.value : undefined;
  };
  const waitFor = async (expr, desc, timeout = 12000, interval = 150) => {
    const t0 = Date.now();
    while (Date.now() - t0 < timeout) {
      try { if (await evalJs(expr)) return true; } catch (e) { /* page transitioning */ }
      await sleep(interval);
    }
    throw new Error('timeout waiting for ' + desc + ' (' + expr.slice(0, 100) + ')');
  };
  const shot = async (name) => {
    const r = await send('Page.captureScreenshot', { format: 'png', fromSurface: true });
    fs.writeFileSync(path.join(SHOTS, name), Buffer.from(r.data, 'base64'));
    console.log('shot:', name);
  };
  const setVal = (sel, value) => evalJs(`(() => { const el = document.querySelector(${JSON.stringify(sel)}); el.value = ${JSON.stringify(value)}; el.dispatchEvent(new Event('input', { bubbles: true })); el.dispatchEvent(new Event('change', { bubbles: true })); return true; })()`);
  const click = (sel) => evalJs(`(() => { const el = document.querySelector(${JSON.stringify(sel)}); if (!el) return false; el.click(); return true; })()`);
  const clickText = (sel, text) => evalJs(`(() => { const el = Array.from(document.querySelectorAll(${JSON.stringify(sel)})).find(e => e.textContent.includes(${JSON.stringify(text)})); if (!el) return false; el.click(); return true; })()`);

  await send('Runtime.enable'); await send('Page.enable'); await send('Log.enable'); await send('Network.enable');
  await send('Emulation.setDeviceMetricsOverride', { width: 1500, height: 1150, deviceScaleFactor: 1, mobile: false });
  await send('Page.navigate', { url: BASE + '/' });
  await waitFor(`document.readyState === 'complete' && !document.getElementById('splash')`, 'app init', 10000);

  // ---------- 1) First-run wizard ----------
  await waitFor(`!document.getElementById('wizard').classList.contains('hidden')`, 'wizard visible');
  check('wizard opens automatically on first run', true);
  await sleep(300);
  await shot('01-setup-step1.png');

  await click('#wizNext1');
  await waitFor(`document.querySelector('[data-wstep="2"]').classList.contains('hidden') === false`, 'wizard step 2');
  // wait for automatic probe to finish (status spinner disappears)
  await waitFor(`document.getElementById('probeStatus').textContent.trim() === ''`, 'auto probe finished', 8000);
  await sleep(200);
  await setVal('#manualHost', FAKE_HOST);
  await click('#btnManualProbe');
  await waitFor(`!!document.querySelector('.probe-item.selected') && document.querySelector('.probe-item.selected .pi-main b').textContent.includes('${FAKE_HOST}')`, 'manual probe selected', 8000);
  check('manual probe selects fake Huawei modem', true);
  await shot('02-setup-step2.png');

  await click('#wizNext2');
  await waitFor(`document.querySelector('[data-wstep="3"]').classList.contains('hidden') === false`, 'wizard step 3');
  await setVal('#wizPassword', 'definitely-wrong');
  await click('#wizConnectBtn');
  await waitFor(`!document.getElementById('setupError').classList.contains('hidden') && document.getElementById('setupError').textContent.includes('اشتباه')`, 'wrong password error shown', 8000);
  check('wizard shows friendly wrong-password error', true);
  await sleep(200);
  await shot('03-setup-step3-error.png');

  await setVal('#wizPassword', FAKE_PW);
  await click('#wizConnectBtn');
  await waitFor(`document.querySelector('[data-wstep="4"]').classList.contains('hidden') === false`, 'wizard success', 12000);
  const sucDevice = await evalJs(`document.getElementById('sucDevice').textContent`);
  check('wizard success shows modem model', /N5368X/.test(sucDevice), sucDevice);
  await sleep(200);
  await shot('04-setup-success.png');
  await click('#wizEnter');
  await waitFor(`document.getElementById('wizard').classList.contains('hidden')`, 'wizard closed');

  // ---------- 2) Dashboard live ----------
  await waitFor(`document.getElementById('stCount').textContent !== '0' && /مودم آنلاین/.test(document.getElementById('pillConn').textContent)`, 'live samples flowing', 10000);
  await sleep(7000); // let the chart accumulate a nice history + session average
  const dash = await evalJs(`JSON.stringify({
    conn: document.getElementById('pillConn').textContent,
    net: document.getElementById('pillNet').textContent,
    rate: document.getElementById('pillRate').textContent,
    nr: document.getElementById('nrRsrp').textContent,
    nrBand: document.getElementById('nrBand').textContent,
    lte: document.getElementById('lteRsrp').textContent,
    ltePci: document.getElementById('ltePci').textContent,
    score: document.getElementById('scoreVal').textContent,
    sumPlmn: document.getElementById('sumPlmn').textContent,
    sumDown: document.getElementById('sumDown').textContent,
    sumToday: document.getElementById('sumToday').textContent,
    stCount: document.getElementById('stCount').textContent,
    overflow: document.documentElement.scrollWidth - window.innerWidth
  })`);
  const d = JSON.parse(dash);
  console.log('dashboard snapshot:', dash);
  check('header shows modem online', /مودم آنلاین/.test(d.conn), d.conn);
  check('5G NSA pill visible', /5G/.test(d.net), d.net);
  check('NR RSRP displayed', /^-?\d+$/.test(d.nr), d.nr);
  check('NR band derived (n78)', /n78/.test(d.nrBand), d.nrBand);
  check('LTE PCI displayed', /^\d+$/.test(d.ltePci), d.ltePci);
  check('score displayed', /^\d+$/.test(d.score), d.score);
  check('operator resolved', /ایرانسل/.test(d.sumPlmn), d.sumPlmn);
  check('traffic rates displayed', /\/s/.test(d.sumDown), d.sumDown);
  check('chart has samples', Number(d.stCount) >= 8, d.stCount);
  check('no horizontal overflow (desktop dashboard)', d.overflow <= 1, String(d.overflow));
  await shot('dashboard-desktop.png');

  // ---------- 3) Direction finder ----------
  await click('.nav-item[data-page="direction"]');
  await waitFor(`document.getElementById('page-direction').classList.contains('active')`, 'direction page');
  await sleep(300);
  await click('#btnScan');
  await waitFor(`document.getElementById('scanBanner').classList.contains('show')`, 'scan started');
  await sleep(3200); // one sector completes + second in progress
  await click('#btnScanNext');
  await sleep(3000);
  await click('#btnScanNext');
  await sleep(3000);
  await click('#btnScanStop');
  await waitFor(`document.getElementById('binCount').textContent !== '0'`, 'direction bins recorded', 5000);
  const dir = await evalJs(`JSON.stringify({
    heading: document.getElementById('headingVal').textContent,
    binCount: document.getElementById('binCount').textContent,
    binAvg: document.getElementById('binAvg').textContent,
    overflow: document.documentElement.scrollWidth - window.innerWidth
  })`);
  console.log('direction snapshot:', dir);
  const dd = JSON.parse(dir);
  check('direction bins recorded', Number(dd.binCount) > 0, dd.binCount);
  check('direction avg RSRP shown', /dBm/.test(dd.binAvg), dd.binAvg);
  check('no horizontal overflow (desktop direction)', dd.overflow <= 1, String(dd.overflow));
  await shot('direction-desktop.png');

  // ---------- 4) Cells & places ----------
  await click('.nav-item[data-page="cells"]');
  await waitFor(`document.getElementById('page-cells').classList.contains('active')`, 'cells page');
  await waitFor(`document.getElementById('towerRows').textContent.includes('PCI') || document.getElementById('towerRows').querySelectorAll('tr').length > 1`, 'tower rows populated', 4000).catch(() => {});
  await sleep(700);
  // Save two places at different headings for comparison.
  await setVal('#placeName', 'پشت‌بوم');
  await click('#btnSavePlace');
  await waitFor(`document.getElementById('placeRows').textContent.includes('پشت‌بوم')`, 'first place saved', 5000);
  await click('.nav-item[data-page="direction"]');
  await waitFor(`document.getElementById('page-direction').classList.contains('active')`, 'back to direction');
  await setVal('#headingInput', '135');
  await click('#btnM15');
  await click('#btnP15');
  await sleep(3500);
  await click('.nav-item[data-page="cells"]');
  await waitFor(`document.getElementById('page-cells').classList.contains('active')`, 'cells page again');
  await setVal('#placeName', 'پنجره شمالی');
  await click('#btnSavePlace');
  await waitFor(`document.getElementById('placeRows').textContent.includes('پنجره شمالی')`, 'second place saved', 5000);
  await sleep(900); // let towers table and canvas update
  const cells = await evalJs(`JSON.stringify({
    places: document.querySelectorAll('#placeRows tr').length,
    firstPlace: document.querySelector('#placeRows tr td') ? document.querySelector('#placeRows tr td').textContent : '',
    towers: document.getElementById('towerRows').textContent.slice(0, 80),
    overflow: document.documentElement.scrollWidth - window.innerWidth
  })`);
  console.log('cells snapshot:', cells);
  const cc = JSON.parse(cells);
  check('places table has 2 rows', cc.places === 2, String(cc.places));
  check('tower table populated', /PCI|\d/.test(cc.towers) && !/هنوز/.test(cc.towers), cc.towers);
  check('no horizontal overflow (desktop cells)', cc.overflow <= 1, String(cc.overflow));
  await shot('cells-desktop.png');

  // ---------- 5) Device page, QR, settings ----------
  await click('.nav-item[data-page="device"]');
  await waitFor(`document.getElementById('page-device').classList.contains('active')`, 'device page');
  await waitFor(`document.querySelector('#qrBox svg') !== null`, 'QR rendered');
  await sleep(500);
  const dev = await evalJs(`JSON.stringify({
    name: document.getElementById('devName').textContent,
    fw: document.getElementById('devFirmware').textContent,
    proto: document.getElementById('devProtocol').textContent,
    qr: !!document.querySelector('#qrBox svg'),
    lan: document.getElementById('lanUrlText').textContent,
    settingsVisible: !document.getElementById('settingsForm').classList.contains('hidden'),
    overflow: document.documentElement.scrollWidth - window.innerWidth
  })`);
  console.log('device snapshot:', dev);
  const dv = JSON.parse(dev);
  check('device name shown', /N5368X/.test(dv.name), dv.name);
  check('firmware shown', /10\.0\.5\.2/.test(dv.fw), dv.fw);
  check('protocol shown', /SCRAM/.test(dv.proto), dv.proto);
  check('QR code rendered', dv.qr === true);
  check('LAN URL shown', /^http:\/\//.test(dv.lan), dv.lan);
  check('settings form visible on localhost', dv.settingsVisible === true);
  check('no horizontal overflow (desktop device)', dv.overflow <= 1, String(dv.overflow));
  await shot('device-desktop.png');

  // Settings: change sampling interval through the real form.
  await evalJs(`document.getElementById('settingsCard').scrollIntoView({block:'start'})`);
  await sleep(250);
  await setVal('#setInterval', '1000');
  await click('#btnSaveSettings');
  await waitFor(`!document.getElementById('setResult').classList.contains('hidden') && document.getElementById('setResult').classList.contains('success')`, 'settings save success', 10000);
  check('settings form saves new interval', (await evalJs(`document.getElementById('setResult').textContent`)).includes('ذخیره'));
  await sleep(2200);
  await waitFor(`/مودم آنلاین/.test(document.getElementById('pillConn').textContent) && document.getElementById('stCount').textContent !== '0'`, 'live resumes after settings change', 8000);
  await setVal('#setInterval', '500');
  await click('#btnSaveSettings');
  await waitFor(`document.getElementById('setResult').classList.contains('success') && !document.getElementById('btnSaveSettings').disabled`, 'settings restored', 10000);
  await sleep(1500);

  // QR modal
  await click('#btnShare');
  await waitFor(`!document.getElementById('qrModal').classList.contains('hidden') && !!document.querySelector('#qrModalBox svg')`, 'QR modal open');
  await sleep(250);
  await shot('qr-modal.png');
  await click('#btnQrClose');
  await waitFor(`document.getElementById('qrModal').classList.contains('hidden')`, 'QR modal closed');

  // Light theme on dashboard
  await click('.nav-item[data-page="dashboard"]');
  await waitFor(`document.getElementById('page-dashboard').classList.contains('active')`, 'dashboard again');
  await click('#btnTheme');
  await waitFor(`document.documentElement.dataset.theme === 'light'`, 'light theme');
  await sleep(700);
  await evalJs(`window.scrollTo(0, 0)`);
  await shot('dashboard-light.png');
  await click('#btnTheme');
  await waitFor(`document.documentElement.dataset.theme === 'dark'`, 'dark theme restored');

  // ---------- 6) Mobile viewport ----------
  await send('Emulation.setDeviceMetricsOverride', { width: 390, height: 844, deviceScaleFactor: 2, mobile: true });
  await evalJs(`window.dispatchEvent(new Event('resize')); window.scrollTo(0, 0); true`);
  await sleep(900);
  await click('.bn-item[data-page="dashboard"]');
  await sleep(700);
  const mob = await evalJs(`JSON.stringify({
    overflow: document.documentElement.scrollWidth - window.innerWidth,
    bottomNavVisible: getComputedStyle(document.querySelector('.bottom-nav')).display !== 'none',
    sidebarHidden: getComputedStyle(document.querySelector('.sidebar')).display === 'none',
    nr: document.getElementById('nrRsrp').textContent,
    chart: document.getElementById('chart').width
  })`);
  console.log('mobile snapshot:', mob);
  const mb = JSON.parse(mob);
  check('mobile: bottom nav visible', mb.bottomNavVisible);
  check('mobile: sidebar hidden', mb.sidebarHidden);
  check('mobile: no horizontal overflow (dashboard)', mb.overflow <= 1, String(mb.overflow));
  check('mobile: live data visible', /^-?\d+$/.test(mb.nr), mb.nr);
  await shot('mobile-dashboard.png');

  for (const page of ['direction', 'cells', 'device']) {
    await click(`.bn-item[data-page="${page}"]`);
    await waitFor(`document.getElementById('page-${page}').classList.contains('active')`, 'mobile page ' + page);
    await sleep(650);
    const ov = await evalJs(`document.documentElement.scrollWidth - window.innerWidth`);
    check('mobile: no horizontal overflow (' + page + ')', ov <= 1, String(ov));
    if (page === 'direction') await shot('mobile-direction.png');
    if (page === 'cells') await shot('mobile-cells.png');
    if (page === 'device') await shot('mobile-device.png');
  }

  // ---------- 7) JS console / exceptions ----------
  const exceptions = events.filter((e) => e.method === 'Runtime.exceptionThrown');
  const consoleErrors = events.filter((e) => e.method === 'Runtime.consoleAPICalled' && e.params.type === 'error');
  const logErrors = events.filter((e) => e.method === 'Log.entryAdded' && e.params.entry.level === 'error');
  const failedReqs = events.filter((e) => e.method === 'Network.responseReceived' && e.params.response.status >= 400 && !(e.params.response.status === 422 && e.params.response.url.endsWith('/api/setup/connect')));
  console.log('exceptions:', exceptions.length, 'console errors:', consoleErrors.length, 'log errors:', logErrors.length, 'http>=400:', failedReqs.length);
  if (exceptions.length) console.log(JSON.stringify(exceptions.slice(0, 3).map((e) => e.params.exceptionDetails && e.params.exceptionDetails.text), null, 1));
  if (consoleErrors.length) console.log(JSON.stringify(consoleErrors.slice(0, 3).map((e) => e.params.args && e.params.args.map((a) => a.value || a.description)), null, 1));
  if (failedReqs.length) console.log(JSON.stringify(failedReqs.slice(0, 5).map((e) => [e.params.response.status, e.params.response.url]), null, 1));
  check('no uncaught JS exceptions', exceptions.length === 0, String(exceptions.length));
  check('no console errors', consoleErrors.length === 0, String(consoleErrors.length));
  check('no unexpected HTTP errors', failedReqs.length === 0, failedReqs.map((e) => e.params.response.status + ' ' + e.params.response.url).join(', '));

  try { ws.close(); } catch (e) {}
}

let exitCode = 0;
main().catch((e) => {
  console.error('E2E ERROR:', e.message);
  problems.push('E2E ERROR: ' + e.message);
  exitCode = 1;
}).finally(async () => {
  await sleep(200);
  try { execFileSync('taskkill', ['/PID', String(chrome.pid), '/T', '/F'], { stdio: 'ignore' }); } catch (e) {}
  try { fs.rmSync(profile, { recursive: true, force: true }); } catch (e) {}
  console.log('\n===== SUMMARY =====');
  const failed = results.filter((r) => !r.ok);
  console.log(`${results.length - failed.length}/${results.length} checks passed`);
  if (problems.length) { console.log('PROBLEMS:\n- ' + problems.join('\n- ')); exitCode = 1; }
  process.exit(exitCode);
});
