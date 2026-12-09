// SystemMonitor for OpenDeck — live CPU / RAM / GPU utilisation + CPU / GPU temperature on deck keys.
// Stream Deck SDK v2 protocol over the local WebSocket. Zero dependencies: Node >= 22
// ships a global WebSocket client. Reads /proc + hwmon + amdgpu sysfs only.
//
// Actions (manifest): io.github.mspiechowicz.systemmonitor.{cpu,ram,gpu,cputemp,gputemp}
// Each key is animated at ~10 fps in one of three styles, chosen per key in the settings
// panel (see render.js): sparkline (default), liquid, liquid history.

const fs = require("node:fs");

// ---------- CLI args (-port N -pluginUUID U -registerEvent E -info {...}) ----------
const args = {};
for (let i = 2; i < process.argv.length; i += 2) args[process.argv[i].replace(/^-+/, "")] = process.argv[i + 1];

const log = (...m) => console.error("[systemmonitor]", ...m);
const METRICS = new Set(["cpu", "ram", "gpu", "cputemp", "gputemp"]);

// ---------- stats readers ----------
let lastCpu = null;

function cpuPct() {
  const line = fs.readFileSync("/proc/stat", "utf8").split("\n", 1)[0];
  const f = line.trim().split(/\s+/).slice(1).map(Number);
  const idle = (f[3] || 0) + (f[4] || 0);
  const total = f.reduce((a, b) => a + (b || 0), 0);
  let pct = 0;
  if (lastCpu) {
    const dt = total - lastCpu.total;
    const di = idle - lastCpu.idle;
    if (dt > 0) pct = Math.round(Math.max(0, Math.min(100, (1 - di / dt) * 100)));
  }
  lastCpu = { idle, total };
  return pct;
}

// CPU package temperature from hwmon (k10temp / coretemp / cpu_thermal / zenpower),
// falling back to a matching thermal zone. Returns °C or null when no sensor exists.
let cpuSensor = null; // { dir, file } | false = already looked, nothing found
function cpuTemp() {
  try {
    if (cpuSensor === null) {
      const HWMON_NAMES = ["k10temp", "coretemp", "cpu_thermal", "x86_pkg_temp", "zenpower", "k8temp"];
      let found = null;
      try {
        for (const h of fs.readdirSync("/sys/class/hwmon")) {
          if (!/^hwmon\d+$/.test(h)) continue;
          let name = "";
          try { name = fs.readFileSync(`/sys/class/hwmon/${h}/name`, "utf8").trim(); } catch { continue; }
          if (HWMON_NAMES.includes(name)) { found = { dir: `/sys/class/hwmon/${h}`, file: "temp1_input" }; break; }
        }
      } catch { /* no hwmon */ }
      if (!found) {
        try {
          for (const z of fs.readdirSync("/sys/class/thermal")) {
            if (!/^thermal_zone\d+$/.test(z)) continue;
            let type = "";
            try { type = fs.readFileSync(`/sys/class/thermal/${z}/type`, "utf8").trim(); } catch { continue; }
            if (/x86_pkg_temp|cpu_thermal|k10temp|k8temp|zenpower/.test(type)) { found = { dir: `/sys/class/thermal/${z}`, file: "temp" }; break; }
          }
        } catch { /* no thermal */ }
      }
      cpuSensor = found || false;
    }
    if (!cpuSensor) return null;
    return Number(fs.readFileSync(`${cpuSensor.dir}/${cpuSensor.file}`, "utf8").trim()) / 1000;
  } catch { return null; }
}

function ram() {
  const txt = fs.readFileSync("/proc/meminfo", "utf8");
  const get = (k) => Number((txt.match(new RegExp("^" + k + ":\\s+(\\d+)", "m")) || [0, 0])[1]);
  const total = get("MemTotal"); // kB
  const avail = get("MemAvailable");
  const used = total - avail;
  return { pct: Math.round((used / total) * 100), usedGB: used / 1048576, totalGB: total / 1048576 };
}

let gpuCard = null;
function pickGpu() {
  if (gpuCard) return gpuCard;
  let best = null;
  let bestVram = -1;
  try {
    for (const name of fs.readdirSync("/sys/class/drm")) {
      if (!/^card\d+$/.test(name)) continue;
      const dev = `/sys/class/drm/${name}/device`;
      try {
        if (!fs.readlinkSync(`${dev}/driver`).includes("amdgpu")) continue;
        const vram = Number(fs.readFileSync(`${dev}/mem_info_vram_total`, "utf8"));
        if (vram > bestVram) { bestVram = vram; best = { card: name, dev }; }
      } catch { /* not amdgpu / no vram */ }
    }
  } catch { /* no drm */ }
  gpuCard = best || { card: "card0", dev: "/sys/class/drm/card0/device" };
  return gpuCard;
}

function gpu() {
  const g = pickGpu();
  const out = { card: g.card, util: null, temp: null, name: "" };
  try { out.util = Number(fs.readFileSync(`${g.dev}/gpu_busy_percent`, "utf8").trim()); } catch {}
  try {
    const hw = fs.readdirSync(`${g.dev}/hwmon`).filter((h) => /^hwmon\d+$/.test(h))[0];
    out.temp = Number(fs.readFileSync(`${g.dev}/hwmon/${hw}/temp1_input`, "utf8").trim()) / 1000; // edge °C
  } catch {}
  try { out.name = fs.readFileSync(`${g.dev}/product_name`, "utf8").trim(); } catch {}
  return out;
}

function readStats() {
  return { cpu: cpuPct(), cpuTemp: cpuTemp(), ram: ram(), gpu: gpu(), ts: Date.now() };
}

// ---------- history + smoothed values ----------
// One sample per second per metric (null = sensor missing), 60 s kept for the charts.
const HIST = 60;
const SAMPLE_MS = 1000;
const FRAME_MS = 100; // ~10 fps animation
const { renderKey, STYLES, valueText, METRICS: META } = require("./render.js");

const series = {};
for (const id of METRICS) series[id] = { hist: [], disp: null, v: null, k: 0, totalGB: 0 };
let lastStats = null;
let lastSampleAt = 0;

function pctOrNull(n) { return n == null || !Number.isFinite(n) ? null : n; }

function sample() {
  let st;
  try { st = readStats(); } catch (e) { log("read:", e.message); return; }
  lastStats = st;
  lastSampleAt = Date.now();
  const vals = {
    cpu: st.cpu,
    cputemp: pctOrNull(st.cpuTemp),
    gpu: pctOrNull(st.gpu.util),
    gputemp: pctOrNull(st.gpu.temp),
    ram: st.ram.pct,
  };
  for (const id of METRICS) {
    const s = series[id];
    s.v = vals[id];
    if (!s.hist.length) s.hist = Array(HIST).fill(s.v);
    s.hist.push(s.v);
    if (s.hist.length > HIST) s.hist.shift();
    if (s.disp == null || s.v == null) s.disp = s.v;
    s.totalGB = st.ram.totalGB;
  }
  for (const [ctx, k] of instances) sendTitle(ctx, k.metric);
}

function tickSmooth() {
  const k = Math.max(0, Math.min(1, (Date.now() - lastSampleAt) / SAMPLE_MS));
  for (const id of METRICS) {
    const s = series[id];
    s.k = k;
    if (s.v != null && s.disp != null) s.disp += (s.v - s.disp) * 0.25;
  }
}

function titleFor(metric) {
  const m = META[metric];
  const vt = valueText(m, series[metric].v, series[metric].totalGB);
  return metric === "ram" ? `RAM ${vt.main}/${Math.round(series.ram.totalGB)}GB` : `${m.label} ${vt.main}${vt.unit}`;
}

// ---------- Stream Deck SDK v2 protocol ----------
let ws = null;
const instances = new Map(); // context -> { metric, style, action, lastSvg }

function send(obj) {
  if (ws && ws.readyState === 1) ws.send(JSON.stringify(obj));
}

function sendTitle(ctx, metric) {
  // Title text goes to the SOFTWARE panel only (target 2); hardware gets an empty title
  // (target 1) so it never overlaps the image.
  send({ event: "setTitle", context: ctx, payload: { title: titleFor(metric), target: 2, state: 0 } });
  send({ event: "setTitle", context: ctx, payload: { title: "", target: 1, state: 0 } });
}

const cleanStyle = (s) => (STYLES.includes(s) ? s : "sparkline");

function setStyle(ctx, style) {
  const k = instances.get(ctx);
  if (!k) return;
  k.style = cleanStyle(style);
  k.lastSvg = "";
  send({ event: "setSettings", context: ctx, payload: { style: k.style } });
  send({ event: "sendToPropertyInspector", action: k.action, context: ctx, payload: { type: "state", style: k.style } });
}

function renderAll() {
  if (!lastStats) return;
  tickSmooth();
  const t = Date.now() / 1000;
  for (const [ctx, k] of instances) {
    let svg;
    try { svg = renderKey(k.style, k.metric, series[k.metric], t); } catch (e) { log("render:", e.message); continue; }
    if (svg === k.lastSvg) continue;
    k.lastSvg = svg;
    send({ event: "setImage", context: ctx, payload: { image: "data:image/svg+xml;base64," + Buffer.from(svg).toString("base64"), target: 0, state: 0 } });
  }
}

function handle(msg) {
  const { event, context, payload = {} } = msg;
  switch (event) {
    case "willAppear": {
      const metric = String(msg.action || payload.action || "").split(".").pop();
      const k = {
        metric: METRICS.has(metric) ? metric : "cpu",
        style: cleanStyle(payload.settings && payload.settings.style),
        action: msg.action,
        lastSvg: "",
      };
      instances.set(context, k);
      log("willAppear", context, k.metric, k.style);
      if (lastStats) sendTitle(context, k.metric);
      break;
    }
    case "willDisappear":
      instances.delete(context);
      break;
    case "didReceiveSettings":
      if (instances.has(context)) {
        const k = instances.get(context);
        k.style = cleanStyle(payload.settings && payload.settings.style);
        k.lastSvg = "";
      }
      break;
    case "propertyInspectorDidAppear": {
      const k = instances.get(context);
      if (k) send({ event: "sendToPropertyInspector", action: k.action, context, payload: { type: "state", style: k.style } });
      break;
    }
    case "sendToPlugin": {
      const p = payload || {};
      if (p.type === "setStyle") setStyle(context, p.style);
      else if (p.type === "applyAll") for (const ctx of instances.keys()) setStyle(ctx, p.style);
      break;
    }
    default:
      break; // keyDown/keyUp/... — nothing to do
  }
}

function connect() {
  if (!args.port || !args.pluginUUID || !args.registerEvent) {
    console.error("systemmonitor: missing -port / -pluginUUID / -registerEvent");
    process.exit(1);
  }
  ws = new WebSocket(`ws://127.0.0.1:${args.port}`);
  ws.addEventListener("open", () => {
    ws.send(JSON.stringify({ event: args.registerEvent, uuid: args.pluginUUID }));
    log("registered", args.pluginUUID);
    sample();
    setInterval(sample, SAMPLE_MS);
    setInterval(renderAll, FRAME_MS);
  });
  ws.addEventListener("message", (e) => {
    let msg;
    try { msg = JSON.parse(e.data); } catch { return; }
    try { handle(msg); } catch (err) { console.error("[systemmonitor]", err); }
  });
  ws.addEventListener("close", () => process.exit(0)); // OpenDeck owns our lifetime
  ws.addEventListener("error", () => {});
}

if (require.main === module) connect();
