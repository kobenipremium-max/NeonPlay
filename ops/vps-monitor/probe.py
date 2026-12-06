"""Read one VPS sample using Linux's public counters and systemd."""

import json
import http.client
import os
import pathlib
import re
import shutil
import subprocess
import time


def fields(path, delimiter=None):
    return pathlib.Path(path).read_text().split(delimiter)


def kernel_counters(path):
    lines = [line.split() for line in pathlib.Path(path).read_text().splitlines()]
    return {
        f"{key[0][:-1]}.{name}": int(value)
        for key, row in zip(lines[::2], lines[1::2])
        for name, value in zip(key[1:], row[1:])
    }


def systemd_services():
    units = ["caddy", "pb-server", "pb-match", "postgresql@18-main"]
    try:
        result = subprocess.run(
            ["systemctl", "show", "--no-pager", "-p",
             "Id,ActiveState,SubState,NRestarts", *units],
            capture_output=True, text=True, check=True, timeout=3,
        )
    except (OSError, subprocess.SubprocessError):
        return []
    services = [dict(line.split("=", 1) for line in block.splitlines())
                for block in result.stdout.strip().split("\n\n") if block]
    return [
        {"name": service["Id"].removesuffix(".service"),
         "state": service["ActiveState"] + "/" + service["SubState"],
         "restarts": service.get("NRestarts") or "—"}
        for service in services
    ]


def local_match():
    connection = http.client.HTTPConnection("127.0.0.1", 8091, timeout=2)
    start = time.monotonic()
    try:
        connection.request("GET", "/health")
        response = connection.getresponse()
        data = json.loads(response.read())
        keys = ("peers", "rooms", "goroutines", "memAllocMB")
        return {"up": response.status == 200 and data["ok"], "ms": (time.monotonic() - start) * 1000,
                **{key: data[key] for key in keys}}
    except (OSError, http.client.HTTPException, ValueError, KeyError):
        return {"up": False}
    finally:
        connection.close()


def https_rtt():
    try:
        result = subprocess.run(
            ["ss", "-Htin", "state", "established", "( sport = :443 )"],
            capture_output=True, text=True, check=True, timeout=3,
        )
    except (OSError, subprocess.SubprocessError):
        return {}
    samples = sorted(float(value) for value in re.findall(r"\brtt:([0-9.]+)/", result.stdout))
    if not samples:
        return {}
    return {"https_sockets": len(samples), "https_rtt_p95": samples[(95 * len(samples) - 1) // 100]}


def collect():
    mem = {
        row.split(":")[0]: int(row.split()[1])
        for row in pathlib.Path("/proc/meminfo").read_text().splitlines()
    }
    cpu = list(map(int, fields("/proc/stat", "\n")[0].split()[1:9]))
    disk = shutil.disk_usage("/")
    counters = kernel_counters("/proc/net/snmp") | kernel_counters("/proc/net/netstat")
    interfaces = pathlib.Path("/proc/net/dev").read_text().splitlines()[2:]
    nic = [list(map(int, row.split(":")[1].split())) for row in interfaces
           if row.split(":")[0].strip() != "lo"]
    return {
        "time": time.time(),
        "uptime": float(fields("/proc/uptime")[0]),
        "load": os.getloadavg()[0],
        "cores": os.cpu_count(),
        "cpu": cpu,
        "mem_total": mem["MemTotal"],
        "mem_used": mem["MemTotal"] - mem["MemAvailable"],
        "swap_used": mem["SwapTotal"] - mem["SwapFree"],
        "disk_percent": disk.used / disk.total * 100,
        "established": counters["Tcp.CurrEstab"],
        "retransmits": counters["Tcp.RetransSegs"],
        "out_segments": counters["Tcp.OutSegs"],
        "listen_drops": counters["TcpExt.ListenDrops"],
        "rx_bytes": sum(row[0] for row in nic),
        "tx_bytes": sum(row[8] for row in nic),
        "services": systemd_services(),
        "match": local_match(),
        **https_rtt(),
    }


def rates(current, previous):
    if not previous or not current:
        return {}
    elapsed = current["time"] - previous["time"]
    if elapsed <= 0 or current["uptime"] < previous["uptime"]:
        return {}
    ticks = [after - before for after, before in zip(current["cpu"], previous["cpu"])]
    total = sum(ticks)
    data = {}
    if total > 0 and min(ticks) >= 0:
        busy = sum(ticks[:3]) + ticks[5] + ticks[6]
        data.update(cpu_busy=100 * busy / total, cpu_steal=100 * ticks[7] / total)
    for key in ("rx_bytes", "tx_bytes", "retransmits", "out_segments", "listen_drops"):
        delta = current[key] - previous[key]
        if delta >= 0:
            data[key + "_delta"] = delta
    for direction in ("tx", "rx"):
        key = direction + "_bytes_delta"
        if key in data:
            data[direction + "_mbps"] = data[key] * 8 / (elapsed * 1_000_000)
    return data


if __name__ == "__main__":
    print(json.dumps(collect()))
