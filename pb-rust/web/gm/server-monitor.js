const SAMPLE_MS = 10_000;
const MONITOR_URL = "/api/gm/server-monitor";
const LOCAL_HEALTH_URL = "/health";

const CHARTS = {
  cpu: {
    label: "CPU Server",
    unit: "%",
    series: [
      ["cpu", "CPU aktif"],
      ["steal", "CPU steal"],
    ],
  },
  tcp: {
    label: "Jaringan TCP",
    unit: "",
    series: [
      ["retransmits", "Retransmisi"],
      ["listen_drops", "Listen drops"],
    ],
  },
  match: {
    label: "Layanan Match",
    unit: "",
    series: [
      ["peers", "Koneksi match"],
      ["rooms", "Room aktif"],
    ],
  },
};

const HOST_METRICS = [
  ["cpu_busy", "CPU aktif"],
  ["cpu_steal", "CPU steal"],
  ["ram", "RAM terpakai"],
  ["disk_percent", "Disk terpakai"],
  ["swap_used", "Swap terpakai"],
  ["load", "Beban 1 menit"],
];

const NET_METRICS = [
  ["lobby", "HTTP API lobi (/api/ping)"],
  ["match", "HTTP server lokal (/health)"],
  ["local_match", "HTTP match internal"],
  ["tcp_rtt", "P95 RTT TCP HTTPS"],
  ["retransmits_delta", "Retransmisi TCP / 10 dtk"],
  ["listen_drops_delta", "Listen drops / 10 dtk"],
  ["traffic", "Trafik masuk / keluar"],
];

const SERVICE_NAMES = {
  "caddy": "Caddy Proxy",
  "pb-server": "PB Server",
  "pb-match": "PB Match",
  "postgresql@18-main": "PostgreSQL",
};

const clock = new Intl.DateTimeFormat("id-ID", {
  timeZone: "Asia/Jakarta",
  hour: "2-digit",
  minute: "2-digit",
  second: "2-digit",
});

const decimal = new Intl.NumberFormat("id-ID", { maximumFractionDigits: 1 });
const format = (value, unit = "") => (Number.isFinite(value) ? decimal.format(value) + unit : "—");

async function httpLatency(path, signal) {
  const start = performance.now();
  try {
    const response = await fetch(path, {
      cache: "no-store",
      signal: AbortSignal.any([signal, AbortSignal.timeout(4000)]),
    });
    if (!response.ok) return null;
    const payload = await response.json().catch(() => ({}));
    if (payload && payload.ok === false) return null;
    return performance.now() - start;
  } catch {
    return null;
  }
}

function metricList(metrics) {
  return `<dl class="gm-monitor-list">${metrics
    .map(([key, label]) => `<div><dt>${label}</dt><dd data-metric="${key}">—</dd></div>`)
    .join("")}</dl>`;
}

function plotPath(history, field, start, end, ceiling) {
  const commands = [];
  let previous = 0;
  const span = Math.max(1, end - start);
  for (const sample of history) {
    if (!Number.isFinite(sample[field])) {
      previous = 0;
      continue;
    }
    const x = 52 + ((sample.time - start) / span) * 722;
    const y = 168 - (sample[field] / ceiling) * 152;
    const point = `${x.toFixed(1)},${y.toFixed(1)}`;
    commands.push(sample.time - previous <= 25 ? `L${point}` : `M${point}h0.1`);
    previous = sample.time;
  }
  return commands.join(" ");
}

function paintChart(element, history, chart, windowSec, end) {
  const start = end - windowSec;
  const visible = history.filter((row) => row.time > start);
  const high = visible.reduce(
    (max, row) => chart.series.reduce((top, [key]) => Math.max(top, row[key] ?? 0), max),
    0
  );
  const ceiling =
    chart.unit === "%" ? Math.max(20, Math.ceil(high / 20) * 20) : Math.max(4, Math.ceil(high / 4) * 4);
  const yAxis = [0, 0.25, 0.5, 0.75, 1].map((fraction) => {
    const y = 168 - fraction * 152;
    return `<path class="gm-monitor-gridline" d="M52,${y}H774"></path>
      <text x="45" y="${y + 4}" text-anchor="end">${format(ceiling * fraction, chart.unit)}</text>`;
  });
  const xAxis = [0, 0.25, 0.5, 0.75, 1].map((fraction) => {
    const x = 52 + fraction * 722;
    const anchor = fraction === 0 ? "start" : fraction === 1 ? "end" : "middle";
    return `<text x="${x}" y="191" text-anchor="${anchor}">${clock
      .format((start + windowSec * fraction) * 1000)
      .slice(0, 5)}</text>`;
  });
  const entries = chart.series.map(([key, name], index) => {
    const values = visible.map((row) => row[key]).filter(Number.isFinite);
    const peak = values.reduce((max, value) => Math.max(max, value), 0);
    const path = plotPath(visible, key, start, end, ceiling);
    return {
      name,
      info: values.length ? `puncak ${format(peak, chart.unit)}` : "menunggu sampel",
      path,
      index,
    };
  });
  element.innerHTML = `
    <svg viewBox="0 0 800 200" class="gm-monitor-plot" role="img" aria-labelledby="monitor-chart-title">
      <title id="monitor-chart-title">${chart.label} — ${entries
        .map(({ name, info }) => `${name}, ${info}`)
        .join("; ")}</title>
      ${yAxis.join("")}${xAxis.join("")}
      ${entries.map(({ path, index }) => `<path class="gm-monitor-line line-${index}" d="${path}"></path>`).join("")}
    </svg>
    <ul class="gm-monitor-legend">${entries
      .map(({ name, info, index }) => `<li><span class="key-${index}" aria-hidden="true"></span>${name}: ${info}</li>`)
      .join("")}</ul>`;
}

function serviceStateBadge(service) {
  if (!service) return `<span class="gm-badge">Menunggu</span>`;
  const raw = String(service.state || "").toLowerCase();
  if (raw === "active/running" || raw === "active" || raw === "running") {
    return `<span class="gm-badge green">Aktif</span>`;
  }
  if (raw === "inactive" || raw === "dead" || raw === "failed" || raw === "stopped") {
    return `<span class="gm-badge red">Terhenti (${service.state})</span>`;
  }
  return `<span class="gm-badge amber">Perhatian (${service.state || "tidak diketahui"})</span>`;
}

export function mountServerMonitor(main, api) {
  main.innerHTML = `
    <div class="gm-section-head">
      <div>
        <h1 class="gm-section-title">Monitor Server</h1>
        <p class="gm-section-sub">Pembaruan otomatis setiap 10 detik — riwayat server tersimpan 24 jam</p>
      </div>
      <p class="gm-monitor-updated" data-updated>Menunggu data…</p>
    </div>
    <p class="gm-monitor-error" role="status" data-error></p>
    <div class="gm-monitor-summary">
      <div class="gm-card"><span>CPU Server</span><strong data-metric="cpu_busy">—</strong></div>
      <div class="gm-card"><span>RAM Server</span><strong data-metric="ram">—</strong></div>
      <div class="gm-card"><span>Koneksi Match</span><strong data-metric="peers">—</strong></div>
      <div class="gm-card"><span>Room Aktif</span><strong data-metric="rooms">—</strong></div>
    </div>
    <section class="gm-card" aria-labelledby="monitor-history-title">
      <div class="gm-monitor-controls">
        <h2 class="gm-card-title" id="monitor-history-title">Riwayat Performa Server</h2>
        <div class="gm-field" style="min-width:170px;">
          <label class="gm-label" for="monitor-chart-sel">Jenis Grafik</label>
          <select class="gm-select" id="monitor-chart-sel" data-chart>
            <option value="cpu">CPU Server</option>
            <option value="tcp">Jaringan TCP</option>
            <option value="match">Layanan Match</option>
          </select>
        </div>
        <div class="gm-field" style="min-width:160px;">
          <label class="gm-label" for="monitor-range-sel">Rentang Waktu</label>
          <select class="gm-select" id="monitor-range-sel" data-range>
            <option value="900">15 menit</option>
            <option value="3600">1 jam</option>
            <option value="86400">24 jam</option>
          </select>
        </div>
      </div>
      <div data-plot></div>
    </section>
    <div class="gm-monitor-details">
      <section class="gm-card"><h2 class="gm-card-title">Kapasitas Host</h2>${metricList(HOST_METRICS)}</section>
      <section class="gm-card">
        <h2 class="gm-card-title">Jaringan &amp; Latensi</h2>
        ${metricList(NET_METRICS)}
        <p class="gm-monitor-note">Latensi HTTP diukur langsung dari browser ke endpoint server aktif.</p>
      </section>
      <section class="gm-card">
        <h2 class="gm-card-title" id="monitor-services">Status Layanan</h2>
        <div class="gm-table-wrap" role="region" aria-labelledby="monitor-services" tabindex="0">
          <table class="gm-table">
            <thead>
              <tr>
                <th scope="col" class="gm-sticky">Layanan</th>
                <th scope="col">Status</th>
                <th scope="col" class="num">Restart</th>
              </tr>
            </thead>
            <tbody data-services></tbody>
          </table>
        </div>
      </section>
    </div>`;

  const controller = new AbortController();
  const range = main.querySelector("[data-range]");
  const chart = main.querySelector("[data-chart]");
  const plot = main.querySelector("[data-plot]");
  const status = main.querySelector("[data-error]");
  const updated = main.querySelector("[data-updated]");
  const tbody = main.querySelector("[data-services]");
  const cells = [...main.querySelectorAll("[data-metric]")];

  const services = Object.entries(SERVICE_NAMES).map(([key, name]) => {
    const row = tbody.insertRow();
    const header = document.createElement("th");
    header.scope = "row";
    header.className = "gm-sticky";
    header.textContent = name;
    row.append(header);
    const stateCell = row.insertCell();
    const restarts = row.insertCell();
    restarts.className = "num";
    stateCell.innerHTML = `<span class="gm-badge">Menunggu</span>`;
    restarts.textContent = "—";
    return { key, stateCell, restarts };
  });

  let history = [];
  let serverTime = Date.now() / 1000;
  let timer;
  let loading = false;
  let refreshRange = false;

  const draw = () => paintChart(plot, history, CHARTS[chart.value], Number(range.value), serverTime);

  function showSample(sample, lobbyMs, matchMs) {
    const current = sample?.match || {};
    const readings = {
      cpu_busy: format(sample?.cpu_busy, "%"),
      cpu_steal: format(sample?.cpu_steal, "%"),
      ram: sample?.mem_total ? format((sample.mem_used / sample.mem_total) * 100, "%") : "—",
      disk_percent: format(sample?.disk_percent, "%"),
      swap_used: sample ? format(sample.swap_used / 1024, " MiB") : "—",
      load: sample ? `${format(sample.load)} (${format(sample.cores)} vCPU)` : "—",
      lobby: format(lobbyMs, " ms"),
      match: format(matchMs, " ms"),
      local_match: current.up === false ? "Gagal" : format(current.ms, " ms"),
      tcp_rtt: sample?.https_sockets
        ? `${format(sample.https_rtt_p95, " ms")} (${format(sample.https_sockets)} koneksi)`
        : "—",
      retransmits_delta: format(sample?.retransmits_delta),
      listen_drops_delta: format(sample?.listen_drops_delta),
      traffic: sample ? `${format(sample.rx_mbps)} / ${format(sample.tx_mbps)} Mb/s` : "—",
      peers: format(current.peers),
      rooms: format(current.rooms),
    };
    for (const cell of cells) {
      cell.textContent = readings[cell.dataset.metric] ?? "—";
    }
    for (const row of services) {
      const service = sample?.services?.find((item) => item.name === row.key);
      row.stateCell.innerHTML = serviceStateBadge(service);
      row.restarts.textContent = service?.restarts ?? "—";
    }
    updated.textContent = sample
      ? `Sampel terakhir: ${clock.format(sample.time * 1000)} WIB`
      : "Menunggu sampel server…";
  }

  async function refresh() {
    if (loading || controller.signal.aborted) return;
    clearTimeout(timer);
    loading = true;
    refreshRange = false;
    const windowSec = Number(range.value);
    const query = new URLSearchParams({
      window: String(windowSec),
      after: String(history.at(-1)?.time ?? 0),
    });
    try {
      const [data, lobbyMs, matchMs] = await Promise.all([
        api(`${MONITOR_URL}?${query}`, { cache: "no-store", signal: controller.signal }),
        httpLatency("/api/ping", controller.signal),
        httpLatency(LOCAL_HEALTH_URL, controller.signal),
      ]);
      if (controller.signal.aborted || refreshRange) return;
      serverTime = data.now || Date.now() / 1000;
      const incoming = Array.isArray(data.history) ? data.history : [];
      history = history.concat(incoming).filter((row) => row.time > serverTime - windowSec);
      showSample(data.latest, lobbyMs, matchMs);
      const message =
        data.latest && serverTime - data.latest.time > 30
          ? "Sampel server terakhir diterima lebih dari 30 detik yang lalu."
          : "";
      if (status.textContent !== message) status.textContent = message;
      draw();
    } catch (error) {
      if (!controller.signal.aborted) status.textContent = `Pembaruan monitor gagal: ${error.message}`;
    } finally {
      loading = false;
      if (!controller.signal.aborted) timer = setTimeout(refresh, refreshRange ? 0 : SAMPLE_MS);
    }
  }

  chart.addEventListener("change", draw);
  range.addEventListener("change", () => {
    history = [];
    refreshRange = true;
    draw();
    void refresh();
  });

  draw();
  void refresh();

  return () => {
    controller.abort();
    clearTimeout(timer);
  };
}
