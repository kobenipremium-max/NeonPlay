import base64
import hashlib
import hmac
import html
import json
import mimetypes
import os
import time
import urllib.error
import urllib.parse
import urllib.request
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from pathlib import Path

WEB_PORT = int(os.environ.get("PB_WEB_PORT", "8092"))
MATCH_HTTP = os.environ.get("PB_MATCH_HTTP", "http://127.0.0.1:8091").rstrip("/")
MATCH_PORT = int(os.environ.get("PB_MATCH_PORT", "8091"))
TICKET_SECRET_RAW = os.environ.get("PB_TICKET_SECRET", "00112233445566778899aabbccddeeff")

WEB_DIST_DIR = (Path(__file__).resolve().parent.parent / "web-dist").resolve()

UNIQUE_ROOM_ID = 0x00100007  # 1048583
ROOM_SEED = 0x02401004       # 37752836
ROOM_KEY = "100007-2401004"
SIGNAL_TTL_MS = 3 * 3600 * 1000

EXPLICIT_MIME = {
    ".wasm": "application/wasm",
    ".js": "text/javascript; charset=utf-8",
    ".mjs": "text/javascript; charset=utf-8",
    ".html": "text/html; charset=utf-8",
    ".css": "text/css; charset=utf-8",
    ".json": "application/json; charset=utf-8",
    ".glb": "model/gltf-binary",
    ".png": "image/png",
    ".svg": "image/svg+xml",
}


def secret_from_env(raw: str) -> bytes:
    if not raw:
        return b""
    if len(raw) % 2 == 0 and all(c in "0123456789abcdefABCDEF" for c in raw):
        try:
            decoded = bytes.fromhex(raw)
            if decoded:
                return decoded
        except ValueError:
            pass
    return raw.encode("utf-8")


def mint_signal_ticket(secret_bytes: bytes, key: str, slot: int, player_id: int, now_ms: int) -> str:
    exp_sec = (now_ms + SIGNAL_TTL_MS) // 1000
    payload = f"{key}.{slot}.{player_id}.{exp_sec}"
    body = base64.urlsafe_b64encode(payload.encode("utf-8")).rstrip(b"=").decode("ascii")
    digest = hmac.new(secret_bytes, body.encode("ascii"), hashlib.sha256).digest()
    sig = base64.urlsafe_b64encode(digest).rstrip(b"=").decode("ascii")
    return f"{body}.{sig}"


def probe_match_health() -> dict:
    try:
        req = urllib.request.Request(f"{MATCH_HTTP}/health", method="GET")
        with urllib.request.urlopen(req, timeout=0.8) as resp:
            data = json.loads(resp.read().decode("utf-8"))
            return {
                "online": bool(data.get("ok", False)),
                "rooms": int(data.get("rooms", 0)),
                "peers": int(data.get("peers", 0)),
                "relayed": int((data.get("stats") or {}).get("relayed", 0)),
            }
    except Exception as exc:
        return {"online": False, "rooms": 0, "peers": 0, "relayed": 0, "error": str(exc)}


def post_internal_respawn(slot: int, account_id: int, player_id: int, now_ms: int) -> None:
    payload = {
        "uniqueRoomId": UNIQUE_ROOM_ID,
        "roomSeed": ROOM_SEED,
        "startTick": now_ms - 1000,
        "type": 0,
        "round": 1,
        "slot": slot,
        "respawnCount": 1,
        "accountId": account_id,
        "playerId": player_id,
        "charaId": 602002,
        "leaderSlot": 0,
        "weapons": {
            "primary": 104120,
            "secondary": 103914,
            "melee": 105991,
        },
    }
    raw = json.dumps(payload).encode("utf-8")
    headers = {"Content-Type": "application/json"}
    if TICKET_SECRET_RAW:
        headers["X-PB-Node"] = TICKET_SECRET_RAW
    req = urllib.request.Request(
        f"{MATCH_HTTP}/internal/respawn",
        data=raw,
        headers=headers,
        method="POST",
    )
    with urllib.request.urlopen(req, timeout=2.0) as resp:
        if resp.status != 200:
            raise RuntimeError(f"/internal/respawn returned HTTP {resp.status}")


def extract_host_only(host_header: str) -> str:
    if not host_header:
        return "127.0.0.1"
    h = host_header.strip()
    if h.startswith("["):
        end = h.find("]")
        return h[: end + 1] if end != -1 else "127.0.0.1"
    return h.split(":", 1)[0] or "127.0.0.1"


def render_playtest_hub(health: dict) -> bytes:
    online = health.get("online", False)
    rooms = health.get("rooms", 0)
    peers = health.get("peers", 0)
    relayed = health.get("relayed", 0)

    badge_cls = "badge-ok" if online else "badge-err"
    badge_text = "SERVER MATCH AKTIF" if online else "SERVER MATCH MATI"
    status_note = (
        f"Siap dipakai pada {html.escape(MATCH_HTTP)} · Room aktif: {rooms} · Pemain terhubung: {peers}"
        if online
        else f"Tidak dapat menghubungi {html.escape(MATCH_HTTP)} — Arena Latihan Solo tetap bisa dimainkan."
    )

    doc = f"""<!DOCTYPE html>
<html lang="id">
<head>
  <meta charset="utf-8" />
  <meta name="viewport" content="width=device-width, initial-scale=1.0" />
  <title>PB Neon Rust — Pusat Uji Coba</title>
  <style>
    * {{ box-sizing: border-box; margin: 0; padding: 0; }}
    body {{
      background: #0b1120;
      color: #f8fafc;
      font-family: system-ui, -apple-system, "Segoe UI", Roboto, sans-serif;
      font-size: 15px;
      line-height: 1.55;
      padding: 32px 20px 56px;
    }}
    .wrap {{
      max-width: 960px;
      margin: 0 auto;
      display: flex;
      flex-direction: column;
      gap: 24px;
    }}
    .header {{
      display: flex;
      flex-wrap: wrap;
      justify-content: space-between;
      align-items: flex-start;
      gap: 16px;
      padding-bottom: 20px;
      border-bottom: 1px solid #1e293b;
    }}
    h1 {{
      font-size: 32px;
      font-weight: 700;
      letter-spacing: -0.01em;
      color: #f8fafc;
      line-height: 1.2;
    }}
    .subtitle {{
      margin-top: 6px;
      color: #94a3b8;
      font-size: 15px;
    }}
    .status-box {{
      background: #111827;
      border: 1px solid #1e293b;
      border-radius: 10px;
      padding: 16px 20px;
      display: flex;
      flex-wrap: wrap;
      align-items: center;
      justify-content: space-between;
      gap: 16px;
    }}
    .metric-row {{
      display: flex;
      align-items: baseline;
      gap: 14px;
      flex-wrap: wrap;
    }}
    .metric {{
      font-size: 28px;
      font-weight: 700;
      color: #f8fafc;
    }}
    .badge {{
      display: inline-flex;
      align-items: center;
      padding: 6px 12px;
      border-radius: 6px;
      font-size: 14px;
      font-weight: 700;
      letter-spacing: 0.02em;
    }}
    .badge-ok {{
      background: rgba(16, 185, 129, 0.14);
      color: #34d399;
      border: 1px solid rgba(16, 185, 129, 0.35);
    }}
    .badge-err {{
      background: rgba(239, 68, 68, 0.14);
      color: #f87171;
      border: 1px solid rgba(239, 68, 68, 0.35);
    }}
    .status-sub {{
      color: #cbd5e1;
      font-size: 14px;
    }}
    .grid {{
      display: grid;
      grid-template-columns: repeat(auto-fit, minmax(380px, 1fr));
      gap: 18px;
    }}
    .card {{
      background: #111827;
      border: 1px solid #1e293b;
      border-radius: 10px;
      padding: 22px;
      display: flex;
      flex-direction: column;
      justify-content: space-between;
      gap: 16px;
    }}
    .card-featured {{
      border-color: #06b6d4;
    }}
    .card h2 {{
      font-size: 19px;
      font-weight: 700;
      color: #f8fafc;
      margin-bottom: 8px;
    }}
    .card p {{
      color: #cbd5e1;
      font-size: 15px;
    }}
    .actions {{
      display: flex;
      flex-wrap: wrap;
      gap: 10px;
      justify-content: flex-end;
    }}
    .btn {{
      display: inline-flex;
      align-items: center;
      justify-content: center;
      min-height: 46px;
      padding: 10px 18px;
      border-radius: 8px;
      font-size: 15px;
      font-weight: 600;
      text-decoration: none;
      cursor: pointer;
      border: 1px solid #334155;
      background: #1e293b;
      color: #f8fafc;
    }}
    .btn:hover {{
      background: #273549;
    }}
    .btn-primary {{
      background: #06b6d4;
      border-color: #06b6d4;
      color: #0b1120;
    }}
    .btn-primary:hover {{
      background: #22d3ee;
      border-color: #22d3ee;
    }}
    .controls {{
      background: #111827;
      border: 1px solid #1e293b;
      border-radius: 10px;
      padding: 20px 22px;
    }}
    .controls h2 {{
      font-size: 18px;
      font-weight: 700;
      margin-bottom: 12px;
      color: #f8fafc;
    }}
    .key-grid {{
      display: grid;
      grid-template-columns: repeat(auto-fit, minmax(220px, 1fr));
      gap: 10px 18px;
      color: #cbd5e1;
      font-size: 14px;
    }}
    kbd {{
      display: inline-block;
      padding: 2px 7px;
      margin-right: 6px;
      border-radius: 5px;
      background: #1e293b;
      border: 1px solid #334155;
      color: #f8fafc;
      font-family: ui-monospace, SFMono-Regular, Consolas, monospace;
      font-size: 13px;
    }}
  </style>
</head>
<body>
  <main class="wrap">
    <header class="header">
      <div>
        <h1>PB Neon Rust · Pusat Uji Coba</h1>
        <p class="subtitle">Pilih skenario di bawah untuk langsung test play build WebGL2 &amp; server match Rust (Wave 1).</p>
      </div>
      <span class="badge {badge_cls}">{badge_text}</span>
    </header>

    <section class="status-box" aria-label="Status Server Match">
      <div>
        <div class="metric-row">
          <span class="metric">{rooms} Room · {peers} Pemain</span>
          <span class="status-sub">Paket relay: {relayed}</span>
        </div>
        <p class="status-sub">{status_note}</p>
      </div>
      <a class="btn" href="/play">Muat Ulang Status</a>
    </section>

    <section class="grid" aria-label="Skenario Uji">
      <article class="card card-featured">
        <div>
          <h2>1. Arena Latihan Solo (Rekomendasi Pertama)</h2>
          <p>Masuk langsung ke Arena Taktis 3D untuk menguji kontrol kapsul FPS, lompat, jongkok, recoil, ganti 3 senjata Glacier (P90, AUG A3, Kar98k TSR), serta hitmarker dan headshot pada 4 bot target bergerak.</p>
        </div>
        <div class="actions">
          <a class="btn btn-primary" href="/arena">Mulai Latihan Solo</a>
        </div>
      </article>

      <article class="card">
        <div>
          <h2>2. Multiplayer Live 2-Tab (pb-match Rust 30Hz)</h2>
          <p>Buka kedua tombol berikut di dua jendela atau tab browser berdampingan untuk menguji tiket HMAC, sinkronisasi kapsul pemain 30Hz, cipher Udp121, dan ping RTT langsung ke server match Rust.</p>
        </div>
        <div class="actions">
          <a class="btn" href="/launch-mp?slot=0" target="_blank" rel="noopener">Masuk sebagai Slot 0 (Tim CT)</a>
          <a class="btn" href="/launch-mp?slot=1" target="_blank" rel="noopener">Masuk sebagai Slot 1 (Tim Rebel)</a>
        </div>
      </article>

      <article class="card">
        <div>
          <h2>3. Streaming Peta .glb Asli (M. Station CDN)</h2>
          <p>Uji pemuatan mesh peta Point Blank asli (M. Station) dari CDN aset di atas engine Bevy WebGL2 sambil tetap memakai kolider arena latihan.</p>
        </div>
        <div class="actions">
          <a class="btn" href="/index.html?asset_base=https%3A%2F%2Fassets.example.com&amp;map=nstation">Muat Peta M. Station (.glb)</a>
        </div>
      </article>

      <article class="card">
        <div>
          <h2>4. Pratinjau Kontrol Layar Sentuh (Mode HP / APK)</h2>
          <p>Menampilkan Touch HUD Bahasa Indonesia (tombol minimal 44px, D-Pad kiri, bidik kanan, tembak, lompat, dan jongkok) seperti di layar ponsel atau APK.</p>
        </div>
        <div class="actions">
          <a class="btn" href="/index.html?touch=1">Buka Mode Layar Sentuh</a>
        </div>
      </article>
    </section>

    <section class="controls" aria-label="Panduan Kontrol">
      <h2>Panduan Kontrol Cepat (Keyboard &amp; Mouse)</h2>
      <div class="key-grid">
        <div><kbd>Klik Kiri</kbd> Kunci mouse &amp; tembak</div>
        <div><kbd>W A S D</kbd> Bergerak (tahan Shift untuk jalan pelan)</div>
        <div><kbd>Space</kbd> Lompat</div>
        <div><kbd>C</kbd> / <kbd>Ctrl</kbd> Jongkok</div>
        <div><kbd>Q</kbd> Ganti senjata Glacier</div>
        <div><kbd>R</kbd> Isi ulang peluru</div>
        <div><kbd>G</kbd> Kembali ke titik awal</div>
        <div><kbd>Esc</kbd> Lepas kursor mouse</div>
      </div>
    </section>
  </main>
</body>
</html>
"""
    return doc.encode("utf-8")


class PlaytestHandler(BaseHTTPRequestHandler):
    server_version = "PBNeonPlaytest/1.0"

    def log_message(self, fmt: str, *args) -> None:
        pass

    def send_bytes(self, status: int, content_type: str, data: bytes, head_only: bool = False) -> None:
        self.send_response(status)
        self.send_header("Content-Type", content_type)
        self.send_header("Content-Length", str(len(data)))
        self.send_header("Cache-Control", "no-store")
        self.end_headers()
        if not head_only:
            self.wfile.write(data)

    def send_redirect(self, location: str) -> None:
        self.send_response(302)
        self.send_header("Location", location)
        self.send_header("Cache-Control", "no-store")
        self.end_headers()

    def handle_request(self, head_only: bool) -> None:
        parsed = urllib.parse.urlparse(self.path)
        path = parsed.path

        if path in ("/", "/play"):
            health = probe_match_health()
            body = render_playtest_hub(health)
            self.send_bytes(200, "text/html; charset=utf-8", body, head_only=head_only)
            return

        if path == "/arena":
            self.send_redirect("/index.html")
            return

        if path == "/launch-mp":
            qs = urllib.parse.parse_qs(parsed.query)
            try:
                slot = int(qs.get("slot", ["0"])[0])
            except ValueError:
                slot = 0
            slot = max(0, min(15, slot))
            account_id = 101 + slot
            player_id = 1001 + slot
            now_ms = int(time.time() * 1000)

            try:
                post_internal_respawn(slot, account_id, player_id, now_ms)
            except Exception as exc:
                err_html = (
                    f"<h1>Gagal menyiapkan slot {slot} di pb-match</h1>"
                    f"<p>{html.escape(str(exc))}</p>"
                    f"<p><a href='/play'>Kembali ke Pusat Uji Coba</a></p>"
                ).encode("utf-8")
                self.send_bytes(502, "text/html; charset=utf-8", err_html, head_only=head_only)
                return

            secret_bytes = secret_from_env(TICKET_SECRET_RAW)
            ticket = mint_signal_ticket(secret_bytes, ROOM_KEY, slot, player_id, now_ms)
            host_only = extract_host_only(self.headers.get("Host", ""))
            match_ws = f"ws://{host_only}:{MATCH_PORT}/match"
            query = urllib.parse.urlencode(
                {
                    "match_ws": match_ws,
                    "room": ROOM_KEY,
                    "slot": slot,
                    "account_id": account_id,
                    "ticket": ticket,
                }
            )
            self.send_redirect(f"/index.html?{query}")
            return

        rel = urllib.parse.unquote(path.lstrip("/"))
        if not rel:
            rel = "index.html"
        target = (WEB_DIST_DIR / rel).resolve()
        try:
            target.relative_to(WEB_DIST_DIR)
        except ValueError:
            self.send_bytes(403, "text/plain; charset=utf-8", b"Forbidden", head_only=head_only)
            return

        if not target.is_file():
            self.send_bytes(404, "text/plain; charset=utf-8", b"Not Found", head_only=head_only)
            return

        ext = target.suffix.lower()
        ctype = EXPLICIT_MIME.get(ext) or mimetypes.guess_type(str(target))[0] or "application/octet-stream"
        data = target.read_bytes()
        self.send_bytes(200, ctype, data, head_only=head_only)

    def do_GET(self) -> None:
        self.handle_request(head_only=False)

    def do_HEAD(self) -> None:
        self.handle_request(head_only=True)


def main() -> None:
    if not WEB_DIST_DIR.is_dir():
        raise SystemExit(f"web-dist not found at {WEB_DIST_DIR}")
    srv = ThreadingHTTPServer(("0.0.0.0", WEB_PORT), PlaytestHandler)
    print(f"[playtest] serving {WEB_DIST_DIR} on http://0.0.0.0:{WEB_PORT}/play (match -> {MATCH_HTTP})", flush=True)
    srv.serve_forever()


if __name__ == "__main__":
    main()
