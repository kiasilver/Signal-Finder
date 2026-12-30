#!/usr/bin/env python3
"""Developer-only fake Huawei HiLink modem for UI development and E2E tests.

It mimics the subset of the HiLink API that Signal Finder uses (SCRAM login,
signal/status/information/traffic/month endpoints) and generates realistic,
slowly fluctuating 5G NSA measurements. It is NOT part of the shipped app.

Usage:
    python scripts/fake_modem.py [--port 8099] [--password admin123]
"""
import argparse
import hashlib
import hmac
import math
import os
import re
import secrets
import threading
import time
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer

SALT = "ef0d6b666319cbb6d15558843e3f8636c35e72a01dc08c224c4aef4056a86934"
ITERS = 1000
PASSWORD = "admin123"

lock = threading.Lock()
sessions = {}          # sid -> {"token", "first", "final"}
active_sid = None
started = time.time()


def compute_proof(password, salt_hex, iters, first_nonce, final_nonce):
    salt = bytes.fromhex(salt_hex)
    salted = hashlib.pbkdf2_hmac("sha256", password.encode(), salt, iters, 32)
    client_key = hmac.new(b"Client Key", salted, hashlib.sha256).digest()
    stored_key = hashlib.sha256(client_key).digest()
    auth_msg = "%s,%s,%s" % (first_nonce, final_nonce, final_nonce)
    sig = hmac.new(auth_msg.encode(), stored_key, hashlib.sha256).digest()
    return bytes(a ^ b for a, b in zip(client_key, sig)).hex()


def tag(body, name):
    m = re.search(r"<%s>(.*?)</%s>" % (name, name), body or "", re.S)
    return m.group(1) if m else None


def new_token():
    return secrets.token_hex(8)


def num(s, default=0):
    try:
        return int(s)
    except Exception:
        return default


def signal_xml():
    t = time.time()
    # Slow waves + a little jitter so charts, score and scan animate realistically.
    nr_rsrp = -78 + 7 * math.sin(t / 14.0) + 3 * math.sin(t / 3.3) + 1.4 * math.sin(t / 0.9)
    nr_sinr = 15 + 6 * math.sin(t / 11.0 + 0.8) + 2 * math.sin(t / 2.1)
    nr_rsrq = -10 + 1.5 * math.sin(t / 17.0)
    lte_rsrp = -69 + 3 * math.sin(t / 12.0 + 1.2)
    lte_sinr = 5 + 4 * math.sin(t / 7.0)
    lte_rsrq = -9 + 1.5 * math.sin(t / 15.0)
    pci = 126 if math.sin(t / 45.0) > -0.6 else 254
    neighbors = "No1:254No2:495No3:17No4:88" if pci != 254 else "No1:126No2:495No3:17"
    return (
        '<?xml version="1.0" encoding="UTF-8"?><response>'
        f"<pci>{pci}</pci><cell_id>0171332-013</cell_id>"
        f"<rsrq>{lte_rsrq:.1f}dB</rsrq><rsrp>{lte_rsrp:.0f}dBm</rsrp><rssi>-31dBm</rssi>"
        f"<sinr>{lte_sinr:.0f}dB</sinr><dlbandwidth>20MHz</dlbandwidth>"
        "<earfcn>DL:1800 UL:19800</earfcn><band>3</band>"
        f"<nei_cellid>{neighbors}</nei_cellid><plmn>43235</plmn><tac>32472</tac>"
        f"<transmode>TM[4]</transmode><enodeb_id>0171332</enodeb_id><cqi0>9</cqi0>"
        f"<nrcqi0>{max(6, min(15, int(round(13 + 2 * math.sin(t / 9.0)))))}</nrcqi0>"
        "<nrdlbandwidth>100MHz</nrdlbandwidth><nrulbandwidth>100MHz</nrulbandwidth>"
        "<nrearfcn>DL:643333 UL:643333</nrearfcn>"
        f"<nrsinr>{nr_sinr:.0f}dB</nrsinr><nrrsrp>{nr_rsrp:.0f}dBm</nrrsrp>"
        f"<nrrsrq>{nr_rsrq:.1f}dB</nrrsrq><nrrank>2</nrrank>"
        f"<nrbler>{max(0, int(18 + 10 * math.sin(t / 5.0)))}</nrbler>"
        "</response>"
    )


def status_xml():
    return (
        "<response><ConnectionStatus>901</ConnectionStatus><EndcStatus>1</EndcStatus>"
        "<SignalIconNr>5</SignalIconNr><SignalIcon>5</SignalIcon>"
        "<CurrentNetworkType>19</CurrentNetworkType><SimStatus>1</SimStatus>"
        f"<CurrentWifiUser>0</CurrentWifiUser><TotalWifiUser>64</TotalWifiUser></response>"
    )


INFO_XML = (
    "<response><DeviceName>HUAWEI N5368X</DeviceName><SerialNumber>ABCDEFGH1234567890</SerialNumber>"
    "<Imei>864067050696180</Imei><HardwareVersion>WDUCCPR0LNR</HardwareVersion>"
    "<SoftwareVersion>10.0.5.2(H1SP9C43)</SoftwareVersion><WebUIVersion>WEBUI 10.0.5.1(W2SP11C43)</WebUIVersion>"
    "<ProductFamily>LTE</ProductFamily><Classify>cpe</Classify><workmode>LTE</workmode>"
    "<supportmode>LTE|WCDMA|GSM</supportmode><Mccmnc>43235</Mccmnc><uptime>7577</uptime></response>"
)


def traffic_xml():
    t = time.time() - started
    down_rate = int(26_000_000 + 9_000_000 * math.sin(t / 4.0) + 4_000_000 * math.sin(t / 1.3))
    up_rate = int(3_500_000 + 1_500_000 * math.sin(t / 3.1 + 1.0))
    base_down, base_up = 42_100_000_000, 3_200_000_000
    return (
        f"<response><CurrentConnectTime>{int(8600 + t)}</CurrentConnectTime>"
        f"<CurrentUpload>{base_up + int(up_rate * t)}</CurrentUpload>"
        f"<CurrentDownload>{base_down + int(down_rate * t)}</CurrentDownload>"
        f"<CurrentDownloadRate>{max(1_200_000, down_rate)}</CurrentDownloadRate>"
        f"<CurrentUploadRate>{max(180_000, up_rate)}</CurrentUploadRate>"
        f"<TotalDownload>{base_down + int(down_rate * t)}</TotalDownload>"
        f"<TotalUpload>{base_up + int(up_rate * t)}</TotalUpload></response>"
    )


def month_xml():
    return (
        "<response><CurrentMonthDownload>487000000000</CurrentMonthDownload>"
        "<CurrentMonthUpload>23800000000</CurrentMonthUpload>"
        "<CurrentDayUsed>12700000000</CurrentDayUsed>"
        "<MonthDuration>1980000</MonthDuration><MonthLastClearTime>2026-12-01</MonthLastClearTime></response>"
    )


class Handler(BaseHTTPRequestHandler):
    protocol_version = "HTTP/1.1"

    def log_message(self, fmt, *args):
        pass

    def _send(self, body, status=200, headers=None, extra=None):
        data = body.encode("utf-8") if isinstance(body, str) else body
        self.send_response(status)
        self.send_header("Content-Type", "text/html; charset=utf-8")
        self.send_header("Content-Length", str(len(data)))
        self.send_header("Cache-Control", "no-cache")
        for k, v in (extra or {}).items():
            self.send_header(k, v)
        for k, v in (headers or {}).items():
            self.send_header(k, v)
        self.end_headers()
        try:
            self.wfile.write(data)
        except (BrokenPipeError, ConnectionResetError, ConnectionAbortedError):
            pass

    def _err(self, code):
        self._send(f'<?xml version="1.0" encoding="UTF-8"?><error><code>{code}</code><message/></error>')

    def _sid(self):
        raw = self.headers.get("Cookie", "")
        for part in raw.split(";"):
            part = part.strip()
            if part.startswith("SessionID="):
                return part[len("SessionID="):].strip()
        return None

    def _body(self):
        n = int(self.headers.get("Content-Length") or 0)
        return self.rfile.read(n).decode("utf-8", "replace") if n else ""

    def _check_post(self):
        sid = self._sid()
        tok = self.headers.get("__RequestVerificationToken", "")
        with lock:
            s = sessions.get(sid)
            if not s:
                self._err("125002")
                return None, None
            if s["token"] != tok:
                self._err("125003")
                return None, None
            return sid, s

    def do_GET(self):
        global active_sid
        path = self.path.split("?")[0]
        if path == "/api/webserver/SesTokInfo":
            sid = self._sid()
            extra = {}
            with lock:
                if sid not in sessions:
                    sid = "sid-" + secrets.token_hex(8)
                    sessions[sid] = {"token": new_token(), "first": None, "final": None}
                    extra["Set-Cookie"] = f"SessionID={sid}; path=/; HttpOnly"
                sessions[sid]["token"] = new_token()
                tok = sessions[sid]["token"]
            body = (
                '<?xml version="1.0" encoding="UTF-8"?><response>'
                f"<SesInfo>{sid}</SesInfo><TokInfo>{tok}</TokInfo></response>"
            )
            self._send(body, extra=extra)
            return

        if path in ("/api/device/signal", "/api/monitoring/status", "/api/device/information",
                    "/api/monitoring/traffic-statistics", "/api/monitoring/month_statistics"):
            sid = self._sid()
            tok = self.headers.get("__RequestVerificationToken", "")
            with lock:
                s = sessions.get(sid)
                if not s or active_sid != sid:
                    self._err("125002")
                    return
                if s["token"] != tok:
                    self._err("125003")
                    return
            if path == "/api/device/signal":
                self._send(signal_xml())
            elif path == "/api/monitoring/status":
                self._send(status_xml())
            elif path == "/api/device/information":
                self._send(INFO_XML)
            elif path == "/api/monitoring/traffic-statistics":
                self._send(traffic_xml())
            else:
                self._send(month_xml())
            return
        self._send("not found", status=404)

    def do_POST(self):
        global active_sid
        path = self.path.split("?")[0]
        body = self._body()
        if path == "/api/user/challenge_login":
            sid, s = self._check_post()
            if not sid:
                return
            first = tag(body, "firstnonce")
            final = (first or "") + "SRV"
            new_tok = new_token()
            with lock:
                s["first"] = first
                s["final"] = final
                s["token"] = new_tok
            out = (
                f"<response><salt>{SALT}</salt><iterations>{ITERS}</iterations>"
                f"<servernonce>{final}</servernonce><newType>0</newType></response>"
            )
            self._send(out, headers={"__RequestVerificationToken": new_tok})
            return
        if path == "/api/user/authentication_login":
            sid, s = self._check_post()
            if not sid:
                return
            proof = tag(body, "clientproof")
            final = tag(body, "finalnonce")
            with lock:
                first, exp_final = s["first"], s["final"]
            if not first or final != exp_final:
                self._err("125003")
                return
            expected = compute_proof(PASSWORD, SALT, ITERS, first, exp_final)
            if proof != expected:
                self._err("108006")
                return
            one, two = new_token(), new_token()
            with lock:
                active_sid = sid
                s["token"] = one
                s["first"] = None
                s["final"] = None
            out = "<response><serversignature>sig</serversignature></response>"
            self._send(out, headers={
                "__RequestVerificationTokenone": one,
                "__RequestVerificationTokentwo": two,
                "__RequestVerificationToken": one + "#" + two,
            })
            return
        if path == "/api/user/login":
            self._send("not found", status=404)
            return
        self._send("not found", status=404)


def main():
    global PASSWORD
    ap = argparse.ArgumentParser()
    ap.add_argument("--port", type=int, default=8099)
    ap.add_argument("--host", default="127.0.0.1")
    ap.add_argument("--password", default=os.environ.get("FAKE_MODEM_PASSWORD", "admin123"))
    args = ap.parse_args()
    PASSWORD = args.password
    srv = ThreadingHTTPServer((args.host, args.port), Handler)
    print(f"Fake Huawei modem listening on http://{args.host}:{args.port} (password: {PASSWORD})", flush=True)
    try:
        srv.serve_forever()
    except KeyboardInterrupt:
        pass


if __name__ == "__main__":
    main()
