import http.client
import json
import os
import socketserver
import subprocess
import tempfile
import threading
import time
from http.server import BaseHTTPRequestHandler
from pathlib import Path


BACKEND = "pblabs-lan-backend-1"
RUNNERS = tuple(f"pb-external-ai-channel{i}" for i in range(1, 12))
API_PATH = "/api/gm/bots"
BACKEND_HOST = "10.0.0.10"
PUBLIC_ORIGIN = "https://example.com"
SOCKET_GROUP = "www-data"
SOCKET_PATH = "/run/pblabs-gm-bots/control.sock"
ACTION_LOCK = threading.Lock()
LAST_FAILURES = []


def docker(*args):
    return subprocess.run(
        ["/usr/bin/docker", *args], check=True, capture_output=True, text=True, timeout=15
    ).stdout.strip()


def fleet():
    rows = json.loads(docker("inspect", BACKEND, *RUNNERS))
    return rows[0], dict(zip(RUNNERS, rows[1:]))


def same_network(backend, runner):
    backend_pid = backend["State"]["Pid"]
    runner_pid = runner["State"]["Pid"]
    if not backend_pid or not runner_pid:
        return False
    try:
        return os.readlink(f"/proc/{backend_pid}/ns/net") == os.readlink(f"/proc/{runner_pid}/ns/net")
    except FileNotFoundError:
        return False


def fleet_status():
    backend, runners = fleet()
    channels = []
    for channel, runner in enumerate(runners.values(), 1):
        status = runner["State"]["Status"]
        if status == "running":
            status = "active" if same_network(backend, runner) else "disconnected"
        channels.append({"channel": channel, "status": status})
    return channels


def attach_runner(name, runner):
    config = runner["Config"]
    backup = f"{name}-before-panel-{time.time_ns()}"
    args = [
        "create", "--name", name, "--restart", "unless-stopped",
        "--network", f"container:{BACKEND}", "--workdir", config["WorkingDir"],
    ]
    for mount in runner["Mounts"]:
        source = mount["Name"] if mount["Type"] == "volume" else mount["Source"]
        option = f'type={mount["Type"]},source={source},target={mount["Destination"]}'
        args.extend(("--mount", option if mount["RW"] else option + ",readonly"))
    if any("\n" in line or "\r" in line for line in config["Env"]):
        raise ValueError("Unsupported runner environment")
    docker("rename", name, backup)
    created = False
    try:
        with tempfile.NamedTemporaryFile(mode="w") as env:
            env.write("\n".join(config["Env"]) + "\n")
            env.flush()
            docker(*args, "--env-file", env.name, runner["Image"], *config["Cmd"])
            created = True
        docker("stop", "-t", "3", backup)
        docker("start", name)
    except (OSError, subprocess.SubprocessError):
        if created:
            docker("rm", "-f", name)
        docker("rename", backup, name)
        raise


def reconcile(actor_id):
    global LAST_FAILURES
    failures = []
    recovered = 0
    try:
        backend, runners = fleet()
        if not backend["State"]["Running"]:
            failures.extend(range(1, 12))
            return
        for channel, (name, runner) in enumerate(runners.items(), 1):
            if same_network(backend, runner):
                continue
            if docker("inspect", "-f", "{{.Id}}", BACKEND) != backend["Id"]:
                failures.extend(range(channel, 12))
                break
            try:
                if runner["HostConfig"]["NetworkMode"] == f'container:{backend["Id"]}' and not runner["State"]["Running"]:
                    docker("start", name)
                else:
                    attach_runner(name, runner)
                recovered += 1
            except (OSError, subprocess.SubprocessError, ValueError) as error:
                print(f"channel={channel} operation_failed={type(error).__name__}", flush=True)
                failures.append(channel)
    except (OSError, subprocess.SubprocessError, ValueError) as error:
        print(f"fleet_operation_failed={type(error).__name__}", flush=True)
        failures = list(range(1, 12))
    finally:
        LAST_FAILURES = failures
        print(f"gm.bots.ensure actor={actor_id} started={recovered} failed={failures}", flush=True)
        ACTION_LOCK.release()


def check_admin(authorization):
    if not authorization or not authorization.startswith("Bearer ") or len(authorization) > 4096:
        return 401, None
    connection = http.client.HTTPConnection(BACKEND_HOST, 8090, timeout=4)
    try:
        connection.request("GET", "/api/gm/me", headers={"Authorization": authorization})
        response = connection.getresponse()
        if response.status in (401, 403):
            return response.status, None
        if response.status != 200:
            return 503, None
        data = json.loads(response.read(8192))
        actor = data.get("actor", {})
        if data.get("ok") is not True or type(actor.get("playerId")) is not int or type(actor.get("accessLevel")) is not int:
            return 503, None
        if actor["accessLevel"] < 100:
            return 403, None
        return 200, actor["playerId"]
    except (OSError, http.client.HTTPException, ValueError):
        return 503, None
    finally:
        connection.close()


class Handler(BaseHTTPRequestHandler):
    def setup(self):
        self.request.settimeout(8)
        super().setup()

    def log_message(self, *_):
        pass

    def reply(self, code, body):
        raw = json.dumps(body).encode()
        self.send_response(code)
        self.send_header("Content-Type", "application/json")
        self.send_header("Cache-Control", "no-store")
        self.send_header("Content-Length", str(len(raw)))
        self.end_headers()
        self.wfile.write(raw)

    def handle_api(self, start):
        if self.path != API_PATH:
            self.reply(404, {"error": "Endpoint tidak ditemukan."})
            return
        status, actor_id = check_admin(self.headers.get("Authorization"))
        if status != 200:
            self.reply(status, {"error": {
                401: "Login GM diperlukan.",
                403: "Fitur ini khusus Admin / GameMaster.",
                503: "Verifikasi akses GM sedang tidak tersedia.",
            }[status]})
            return
        if start:
            if self.headers.get("Origin") != PUBLIC_ORIGIN:
                self.reply(403, {"error": "Buka tindakan ini melalui panel GM."})
                return
            if ACTION_LOCK.acquire(blocking=False):
                threading.Thread(target=reconcile, args=(actor_id,), daemon=True).start()
            self.reply(202, {"busy": True})
            return
        try:
            channels = fleet_status()
        except (OSError, subprocess.SubprocessError, ValueError):
            self.reply(503, {"error": "Status bot belum tersedia."})
            return
        self.reply(200, {"channels": channels, "busy": ACTION_LOCK.locked(), "failed": LAST_FAILURES})

    def do_GET(self):
        self.handle_api(start=False)

    def do_POST(self):
        self.handle_api(start=True)


if __name__ == "__main__":
    import grp

    socket_path = Path(SOCKET_PATH)
    socket_path.unlink(missing_ok=True)
    with socketserver.ThreadingUnixStreamServer(SOCKET_PATH, Handler) as server:
        os.chown(SOCKET_PATH, 0, grp.getgrnam(SOCKET_GROUP).gr_gid)
        os.chmod(SOCKET_PATH, 0o660)
        server.serve_forever()
