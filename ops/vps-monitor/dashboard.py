"""PB Neon monitoring dashboard for Windows. Run through Buka Dashboard.cmd."""

import concurrent.futures
import http.client
import json
import math
import os
import pathlib
import queue
import sqlite3
import subprocess
import sys
import threading
import time
import tkinter as tk
from datetime import datetime
from tkinter import ttk
from probe import rates

HOST = "deploy@203.0.113.10"
INTERVAL = 10
PROBE = pathlib.Path(__file__).with_name("probe.py")
BG, PANEL, BORDER = "#0d141c", "#15202c", "#2a3948"
INK, MUTED, TEAL, BLUE, AMBER = "#edf5fd", "#a0b2c5", "#60e0c1", "#87adff", "#ffc47c"


class Endpoint:
    def __init__(self, host, path):
        self.connection = http.client.HTTPSConnection(host, timeout=4)
        self.path = path

    def sample(self):
        fresh = self.connection.sock is None
        start = time.monotonic()
        try:
            self.connection.request("GET", self.path)
            response = self.connection.getresponse()
            data = json.loads(response.read())
            if response.status != 200 or data.get("ok") is not True:
                return {}
            return {"ms": round((time.monotonic() - start) * 1000, 1), "fresh": fresh}
        except (OSError, http.client.HTTPException, ValueError):
            self.connection.close()
            return {}


def read_vps():
    try:
        result = subprocess.run(
            ["ssh", "-T", "-o", "BatchMode=yes", "-o", "StrictHostKeyChecking=yes",
             "-o", "ConnectTimeout=4", HOST, "python3 -"],
            input=PROBE.read_bytes(), capture_output=True, check=True, timeout=8,
            creationflags=getattr(subprocess, "CREATE_NO_WINDOW", 0),
        )
        return json.loads(result.stdout), ""
    except FileNotFoundError:
        return {}, "OpenSSH atau berkas probe tidak ditemukan."
    except subprocess.TimeoutExpired:
        return {}, "SSH VPS melewati batas waktu."
    except subprocess.CalledProcessError as error:
        stderr = error.stderr.decode(errors="replace")
        if "Permission denied" in stderr:
            return {}, "Key SSH untuk deploy ditolak VPS."
        if "Host key verification failed" in stderr:
            return {}, "Verifikasi host key VPS gagal."
        return {}, "Probe VPS gagal melalui SSH."
    except ValueError:
        return {}, "Respons probe VPS tidak dapat dibaca."


def poll(samples, stop):
    lobby = Endpoint("example.com", "/api/ping")
    match = Endpoint("match.example.com", "/health")
    previous = {}
    with concurrent.futures.ThreadPoolExecutor(max_workers=3) as workers:
        while not stop.is_set():
            start = time.monotonic()
            futures = [workers.submit(action) for action in (lobby.sample, match.sample, read_vps)]
            lobby_sample, match_sample, (vps, error) = [future.result() for future in futures]
            samples.put({
                "ts": time.time(), "lobby": lobby_sample, "public_match": match_sample,
                "vps": vps, "error": error, **rates(vps, previous),
            })
            previous = vps
            stop.wait(max(0, INTERVAL - (time.monotonic() - start)))
    lobby.connection.close()
    match.connection.close()


def shown(value, unit="", decimals=1):
    return "—" if value is None else f"{value:.{decimals}f}{unit}"


class Dashboard:
    def __init__(self, root):
        self.root = root
        self.inbox = queue.Queue()
        self.stop = threading.Event()
        self.poller = threading.Thread(target=poll, args=(self.inbox, self.stop), daemon=True)
        data_dir = pathlib.Path(os.environ.get("LOCALAPPDATA", pathlib.Path.home())) / "PB Neon Monitor"
        data_dir.mkdir(parents=True, exist_ok=True)
        self.db = sqlite3.connect(data_dir / "samples.sqlite3", timeout=2)
        self.db.execute("CREATE TABLE IF NOT EXISTS samples (ts REAL PRIMARY KEY, data TEXT NOT NULL)")
        self.latest = None
        root.title("PB Neon Monitor")
        root.geometry("1040x720")
        root.minsize(820, 620)
        root.configure(bg=BG)
        root.protocol("WM_DELETE_WINDOW", self.close)
        self.build()
        self.root.after(150, self.read_inbox)

    def build(self):
        style = ttk.Style(self.root)
        style.theme_use("clam")
        style.configure("TCombobox", fieldbackground=PANEL, background=PANEL,
                        foreground=INK, arrowcolor=INK, selectbackground=PANEL, selectforeground=INK)
        style.map("TCombobox", fieldbackground=[("readonly", PANEL)],
                  foreground=[("readonly", INK)])
        body = tk.Frame(self.root, bg=BG, padx=24, pady=18)
        body.pack(fill="both", expand=True)
        header = tk.Frame(body, bg=BG)
        header.pack(fill="x", pady=(0, 16))
        self.label(header, "PB Neon Monitor", 22, bold=True, bg=BG).pack(side="left")
        self.window = tk.StringVar(value="15 menit")
        chooser = ttk.Combobox(header, textvariable=self.window, values=("15 menit", "1 jam", "24 jam"),
                               state="readonly", width=10)
        chooser.pack(side="right")
        chooser.bind("<<ComboboxSelected>>", lambda _: self.draw())
        self.status = self.label(header, "Mengambil sampel pertama …", 10, color=MUTED, bg=BG)
        self.status.pack(side="right", padx=12)

        summary = tk.Frame(body, bg=BG)
        summary.pack(fill="x", pady=(0, 12))
        self.cards = {}
        labels = (("lobby", "HTTP lobi"), ("match", "HTTP match"),
                  ("cpu", "CPU VPS"), ("ram", "RAM VPS"), ("rooms", "Koneksi match"))
        for column, (key, caption) in enumerate(labels):
            summary.grid_columnconfigure(column, weight=1, uniform="metric")
            card = tk.Frame(summary, bg=PANEL, padx=12, pady=9)
            card.grid(row=0, column=column, sticky="nsew", padx=(0 if column == 0 else 7, 0))
            self.label(card, caption, 10, color=MUTED).pack(anchor="w")
            value = self.label(card, "—", 19, bold=True)
            value.pack(anchor="w")
            detail = self.label(card, "", 9, color=MUTED)
            detail.pack(anchor="w")
            self.cards[key] = (value, detail)

        chart_frame = tk.Frame(body, bg=PANEL, padx=12, pady=9)
        chart_frame.pack(fill="both", expand=True, pady=(0, 12))
        chart_header = tk.Frame(chart_frame, bg=PANEL)
        chart_header.pack(fill="x")
        self.chart_mode = tk.StringVar(value="Latensi HTTP")
        chart_chooser = ttk.Combobox(chart_header, textvariable=self.chart_mode,
                                    values=("Latensi HTTP", "CPU VPS", "TCP VPS"),
                                    state="readonly", width=14)
        chart_chooser.pack(side="left")
        chart_chooser.bind("<<ComboboxSelected>>", lambda _: self.draw())
        self.legend = []
        for name, color in (("Lobi", TEAL), ("Match /health", BLUE), ("Koneksi HTTPS baru", AMBER)):
            item = self.label(chart_header, f"● {name}", 9, color=color)
            item.pack(side="right", padx=(10, 0))
            self.legend.append(item)
        self.chart = tk.Canvas(chart_frame, bg=PANEL, height=200, highlightthickness=0)
        self.chart.pack(fill="both", expand=True)
        self.chart.bind("<Configure>", lambda _: self.draw())
        self.graph_stats = self.label(chart_frame, "Sampel setiap 10 detik · P95 dihitung dari koneksi yang dipakai ulang",
                                      9, color=MUTED)
        self.graph_stats.pack(anchor="w")

        details = tk.Frame(body, bg=BG)
        details.pack(fill="x")
        services = tk.Frame(details, bg=PANEL, padx=12, pady=8)
        services.pack(side="left", fill="both", expand=True, padx=(0, 7))
        network = tk.Frame(details, bg=PANEL, padx=12, pady=8)
        network.pack(side="left", fill="both", expand=True, padx=(0, 7))
        host = tk.Frame(details, bg=PANEL, padx=12, pady=8)
        host.pack(side="left", fill="both", expand=True)
        self.rows = {}
        groups = (
            (services, "Service VPS", [("caddy", "Caddy"), ("pb-server", "PB Server"),
                                      ("pb-match", "PB Match"), ("postgresql@18-main", "PostgreSQL")]),
            (network, "Jaringan VPS", [("tcp", "TCP aktif"), ("retrans", "Retransmisi TCP"),
                                       ("drops", "Listen drops"), ("traffic", "Masuk / keluar")]),
            (host, "Kondisi VPS", [("load", "Load 1 menit"), ("storage", "Disk / swap"),
                                  ("remote_rtt", "P95 TCP HTTPS"), ("local_match", "Match via loopback")]),
        )
        for panel, title, rows in groups:
            self.label(panel, title, 12, bold=True).grid(row=0, columnspan=2, sticky="w", pady=(0, 4))
            panel.grid_columnconfigure(1, weight=1)
            for index, (key, caption) in enumerate(rows, 1):
                self.label(panel, caption, 9, color=MUTED).grid(row=index, column=0, sticky="w", pady=2)
                cell = self.label(panel, "—", 9)
                cell.grid(row=index, column=1, sticky="e", padx=(12, 0))
                self.rows[key] = cell

    @staticmethod
    def label(parent, title, size, color=INK, bg=PANEL, bold=False):
        return tk.Label(parent, text=title, bg=bg, fg=color, anchor="w",
                        font=("Segoe UI", size, "bold" if bold else "normal"))

    def read_inbox(self):
        while not self.inbox.empty():
            sample = self.inbox.get_nowait()
            with self.db:
                self.db.execute("INSERT OR IGNORE INTO samples VALUES (?, ?)",
                                (sample["ts"], json.dumps(sample)))
                self.db.execute("DELETE FROM samples WHERE ts < ?", (sample["ts"] - 86400,))
            self.latest = sample
            self.refresh(sample)
        self.root.after(200, self.read_inbox)

    def card(self, key, value, detail):
        self.cards[key][0].configure(text=value)
        self.cards[key][1].configure(text=detail)

    def refresh(self, sample):
        vps = sample["vps"]
        updated = datetime.fromtimestamp(sample["ts"]).strftime("%H:%M:%S")
        error = sample["error"]
        self.status.configure(text=error or f"Terakhir dicek {updated}", fg=AMBER if error else MUTED)
        for key, reading in (("lobby", sample["lobby"]), ("match", sample["public_match"])):
            detail = ("Koneksi baru" if reading["fresh"] else "Koneksi dipakai ulang") if reading else "Tidak terjangkau"
            self.card(key, shown(reading.get("ms"), " ms"), detail)
        self.card("cpu", shown(sample.get("cpu_busy"), "%"),
                  f"Steal {shown(sample.get('cpu_steal'), '%')}")
        used, total = vps.get("mem_used"), vps.get("mem_total")
        self.card("ram", shown(100 * used / total if total else None, "%"),
                  f"{used / 1024:.0f} / {total / 1024:.0f} MiB" if total else "—")
        match = vps.get("match", {})
        self.card("rooms", shown(match.get("peers"), decimals=0),
                  f"{match['rooms']} ruang aktif" if "rooms" in match else "—")
        for key in ("caddy", "pb-server", "pb-match", "postgresql@18-main"):
            service = next((item for item in vps.get("services", []) if item["name"] == key), None)
            value = f"{service['state']} · {service['restarts']}" if service else "—"
            color = TEAL if service and service["state"] == "active/running" else AMBER if service else MUTED
            self.rows[key].configure(text=value, fg=color)
        retransmits = sample.get("retransmits_delta")
        segments = sample.get("out_segments_delta")
        measures = {
            "tcp": shown(vps.get("established"), decimals=0),
            "retrans": f"{retransmits} / {segments} seg." if None not in (retransmits, segments) else "—",
            "drops": shown(sample.get("listen_drops_delta"), decimals=0),
            "traffic": f"{shown(sample.get('rx_mbps'))} / {shown(sample.get('tx_mbps'))} Mb/s",
            "load": f"{vps['load']:.2f} · {vps['cores']} vCPU" if vps else "—",
            "storage": f"{vps['disk_percent']:.0f}% / {vps['swap_used'] / 1024:.0f} MiB" if vps else "—",
            "remote_rtt": (f"{vps['https_rtt_p95']:.0f} ms · {vps['https_sockets']} TCP"
                           if "https_rtt_p95" in vps else "—"),
            "local_match": shown(match.get("ms"), " ms") if match.get("up") else ("Gagal" if match else "—"),
        }
        for key, value in measures.items():
            self.rows[key].configure(text=value)
        self.draw()

    def draw(self):
        if not hasattr(self, "graph_stats"):
            return
        canvas = self.chart
        canvas.delete("all")
        width, height = canvas.winfo_width(), canvas.winfo_height()
        if width < 100 or height < 60:
            return
        span = {"15 menit": 900, "1 jam": 3600, "24 jam": 86400}[self.window.get()]
        end = max(time.time(), self.latest["ts"] if self.latest else 0)
        start = end - span
        records = [json.loads(row[0]) for row in self.db.execute(
            "SELECT data FROM samples WHERE ts >= ? ORDER BY ts", (start,))]
        left, top, right, bottom = 44, 11, width - 17, height - 23
        mode = self.chart_mode.get()
        if mode == "CPU VPS":
            series = (
                ("CPU aktif", TEAL, lambda row: (row.get("cpu_busy"), False)),
                ("CPU steal", BLUE, lambda row: (row.get("cpu_steal"), False)),
            )
            step, unit, suffix = 20, "%", ""
        elif mode == "TCP VPS":
            series = (
                ("Retransmisi", TEAL, lambda row: (row.get("retransmits_delta"), False)),
                ("Listen drops", BLUE, lambda row: (row.get("listen_drops_delta"), False)),
            )
            step, unit, suffix = 4, "", " · perubahan per sampel"
        else:
            series = (
                ("Lobi", TEAL, lambda row: (row["lobby"].get("ms"), row["lobby"].get("fresh"))),
                ("Match /health", BLUE,
                 lambda row: (row["public_match"].get("ms"), row["public_match"].get("fresh"))),
            )
            step, unit, suffix = 40, " ms", " · koneksi dari PC ini"
        self.legend[2].configure(text="● Koneksi HTTPS baru" if mode == "Latensi HTTP" else "")
        values = []
        for (label, color, extract), legend in zip(series, self.legend):
            legend.configure(text=f"● {label}", fg=color)
            values.append([(record["ts"], *extract(record)) for record in records])
        highest = max((value for stream in values for _, value, _ in stream if value is not None), default=0)
        upper = max(step, math.ceil(highest / step) * step)
        for fraction in (0, .25, .5, .75, 1):
            y = bottom - (bottom - top) * fraction
            canvas.create_line(left, y, right, y, fill=BORDER)
            tick = f"{upper * fraction:.0f}" + ("%" if unit == "%" else "")
            canvas.create_text(left - 8, y, anchor="e", fill=MUTED, text=tick)
        for column, fraction in enumerate((0, .25, .5, .75, 1)):
            x = left + (right - left) * fraction
            timestamp = datetime.fromtimestamp(start + span * fraction).strftime("%H:%M")
            canvas.create_text(x, bottom + 13, anchor="w" if not column else "e" if column == 4 else "center",
                               text=timestamp, fill=MUTED)
        if not any(value is not None for stream in values for _, value, _ in stream):
            canvas.create_text(width / 2, height / 2, text="Belum ada sampel untuk grafik ini", fill=MUTED)
        summaries = []
        for (label, color, _), stream in zip(series, values):
            previous = None
            warm = []
            for timestamp, value, fresh in stream:
                if value is None:
                    previous = None
                    continue
                x = left + (right - left) * (timestamp - start) / span
                y = bottom - (bottom - top) * value / upper
                if fresh:
                    canvas.create_oval(x - 3, y - 3, x + 3, y + 3, fill=AMBER, outline="")
                    previous = None
                    continue
                if previous and timestamp - previous[2] < 2.5 * INTERVAL:
                    canvas.create_line(previous[0], previous[1], x, y, fill=color, width=2)
                else:
                    canvas.create_oval(x - 2, y - 2, x + 2, y + 2, fill=color, outline="")
                previous = x, y, timestamp
                warm.append(value)
            if warm:
                p95 = sorted(warm)[math.ceil(len(warm) * .95) - 1]
                summaries.append(f"{label} P95 {p95:.1f}{unit} ({len(warm)} sampel)")
        summary = "  ·  ".join(summaries) or "Sampel setiap 10 detik"
        self.graph_stats.configure(text=summary + suffix)

    def close(self):
        self.stop.set()
        self.db.close()
        self.root.destroy()


if __name__ == "__main__":
    if "--sample" in sys.argv:
        collected = queue.Queue()
        finished = threading.Event()
        thread = threading.Thread(target=poll, args=(collected, finished))
        thread.start()
        print(json.dumps(collected.get(timeout=12), indent=2))
        finished.set()
        thread.join()
    else:
        screen = tk.Tk()
        app = Dashboard(screen)
        app.poller.start()
        screen.mainloop()
