"""Collect VPS history and expose it on loopback after checking GM access."""

import http.client
import json
import logging
import os
import sqlite3
import subprocess
import threading
import time
from contextlib import closing, contextmanager
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from pathlib import Path
from urllib.parse import parse_qs, urlsplit

from probe import collect, rates

INTERVAL = 10
DAY = 86400
DB_FILE = Path(os.environ.get("STATE_DIRECTORY", ".")) / "samples.sqlite3"
ROUTE = "/api/gm/server-monitor"


@contextmanager
def database():
    with closing(sqlite3.connect(DB_FILE, timeout=3)) as db, db:
        yield db


def sample_loop():
    previous = {}
    while True:
        started = time.monotonic()
        try:
            current = collect()
            match = current["match"]
            delta = rates(current, previous)
            sample = {
                **{key: current[key] for key in (
                    "cores", "load", "uptime", "mem_used", "mem_total", "swap_used",
                    "disk_percent", "established", "services", "match",
                )},
                **delta,
                "time": current["time"],
                "https_rtt_p95": current.get("https_rtt_p95"),
                "https_sockets": current.get("https_sockets"),
            }
            trend = {
                "time": current["time"],
                "cpu": delta.get("cpu_busy"),
                "steal": delta.get("cpu_steal"),
                "retransmits": delta.get("retransmits_delta"),
                "listen_drops": delta.get("listen_drops_delta"),
                "peers": match.get("peers"),
                "rooms": match.get("rooms"),
            }
            with database() as db:
                db.execute("INSERT OR IGNORE INTO sample VALUES (?, ?, ?)",
                           (current["time"], json.dumps(sample), json.dumps(trend)))
                db.execute("DELETE FROM sample WHERE time < ?", (current["time"] - DAY,))
            previous = current
        except (OSError, KeyError, ValueError, sqlite3.Error, subprocess.SubprocessError):
            logging.exception("VPS sample failed")
            previous = {}
        time.sleep(max(0, INTERVAL - (time.monotonic() - started)))


def check_gm(authorization):
    if not authorization or not authorization.startswith("Bearer "):
        return 401
    connection = http.client.HTTPConnection("127.0.0.1", 8090, timeout=3)
    try:
        connection.request("GET", "/api/gm/me", headers={"Authorization": authorization})
        reply = connection.getresponse()
        if reply.status in (401, 403):
            return reply.status
        if reply.status != 200:
            return 503
        data = json.loads(reply.read(8192))
        return 200 if data["ok"] is True and data["actor"]["accessLevel"] >= 50 else 403
    except (OSError, http.client.HTTPException, KeyError, TypeError, ValueError):
        return 503
    finally:
        connection.close()


class Handler(BaseHTTPRequestHandler):
    def setup(self):
        super().setup()
        self.connection.settimeout(5)

    def log_message(self, *_):
        pass

    def reply(self, status, payload):
        body = json.dumps(payload, separators=(",", ":")).encode()
        self.send_response(status)
        self.send_header("Content-Type", "application/json; charset=utf-8")
        self.send_header("Cache-Control", "private, no-store")
        self.send_header("Content-Length", str(len(body)))
        self.end_headers()
        try:
            self.wfile.write(body)
        except (BrokenPipeError, ConnectionResetError):
            pass

    def do_GET(self):
        url = urlsplit(self.path)
        if url.path != ROUTE:
            self.reply(404, {"error": "Endpoint tidak ditemukan."})
            return
        status = check_gm(self.headers.get("Authorization"))
        if status != 200:
            self.reply(status, {"error": {
                401: "Login GM diperlukan.",
                403: "Akses Server Monitor memerlukan akun GM.",
                503: "Verifikasi sesi GM sementara tidak tersedia.",
            }[status]})
            return
        try:
            values = parse_qs(url.query, max_num_fields=2)
            window = int(values.get("window", ["900"])[0])
            after = float(values.get("after", ["0"])[0])
            if window not in (900, 3600, DAY) or not 0 <= after < float("inf"):
                raise ValueError
        except ValueError:
            self.reply(400, {"error": "Rentang riwayat tidak valid."})
            return
        now = time.time()
        try:
            with database() as db:
                db.execute("BEGIN")
                latest = db.execute("SELECT detail FROM sample ORDER BY time DESC LIMIT 1").fetchone()
                trends = db.execute("SELECT trend FROM sample WHERE time > ? ORDER BY time",
                                    (max(now - window, after),)).fetchall()
        except sqlite3.Error:
            self.reply(503, {"error": "Riwayat sementara tidak tersedia."})
            return
        self.reply(200, {
            "now": now,
            "latest": json.loads(latest[0]) if latest else None,
            "history": [json.loads(row[0]) for row in trends],
        })


if __name__ == "__main__":
    with database() as db:
        db.execute("PRAGMA journal_mode=WAL")
        db.execute("CREATE TABLE IF NOT EXISTS sample (time REAL PRIMARY KEY, detail TEXT, trend TEXT)")
    threading.Thread(target=sample_loop, daemon=True).start()
    ThreadingHTTPServer(("127.0.0.1", 8097), Handler).serve_forever()
