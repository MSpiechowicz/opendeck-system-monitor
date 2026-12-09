// SystemMonitor for OpenDeck — live CPU / RAM / GPU utilisation + CPU / GPU temperature on deck keys.
// Stream Deck SDK v2 protocol over the local WebSocket. Zero dependencies: Node >= 22
// ships a global WebSocket client. Reads /proc + hwmon + amdgpu sysfs only.
//
// Actions (manifest): io.github.mspiechowicz.systemmonitor.{cpu,ram,gpu,cputemp,gputemp}
// Each key gets its own accent colour + label so the metric is recognisable at a glance:
//   CPU  cyan chip   RAM  green stick   GPU  orange card   CPU temp  amber   GPU temp  red

const fs = require("node:fs");

// ---------- CLI args (-port N -pluginUUID U -registerEvent E -info {...}) ----------
const args = {};
for (let i = 2; i < process.argv.length; i += 2) args[process.argv[i].replace(/^-+/, "")] = process.argv[i + 1];

const log = (...m) => console.error("[systemmonitor]", ...m);
const TICK_MS = 1000;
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

// ---------- visualisation ----------
const ACCENT = { cpu: "#4cc2ff", ram: "#3ddc84", gpu: "#ff7847", cputemp: "#ffb020", gputemp: "#ff5252" };
const BG = "#0d1117";
const TRACK = "#23262e";

const esc = (s) => String(s).replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;");
const barColor = (p) => (p < 60 ? "#3ddc84" : p < 85 ? "#ffb020" : "#ff5252");

function frame(inner, border) {
  // Elgato-style key: dark tile + inner rounded rect with a coloured glowing border.
  return `<svg xmlns="http://www.w3.org/2000/svg" width="144" height="144" viewBox="0 0 144 144">` +
    `<rect width="144" height="144" rx="10" fill="${BG}"/>` +
    `<rect x="9" y="9" width="126" height="126" rx="14" fill="${border}" fill-opacity="0.10" stroke="${border}" stroke-opacity="0.9" stroke-width="3"/>` +
    inner + `</svg>`;
}

function bar(x, y, w, h, pct, color) {
  const fill = Math.round(Math.max(0, Math.min(100, pct)) / 100 * w);
  return `<rect x="${x}" y="${y}" width="${w}" height="${h}" rx="${h / 3}" fill="${TRACK}"/>` +
    (fill > 0 ? `<rect x="${x}" y="${y}" width="${fill}" height="${h}" rx="${h / 3}" fill="${color}"/>` : "");
}

function svgFor(metric, s) {
  // Uniform layout for every key: coloured inner border, centred main value (auto-fit
  // font size), centred sub-label, thin utilisation bar at the bottom — same slots always.
  const accent = ACCENT[metric] || ACCENT.cpu;

  let main, sub, pct;
  if (metric === "cpu") { pct = s.cpu; main = `${pct}%`; sub = "CPU load"; }
  else if (metric === "ram") { pct = s.ram.pct; main = `${s.ram.usedGB.toFixed(1)}`; sub = `${pct}% of ${s.ram.totalGB.toFixed(0)} GB`; }
  else if (metric === "gpu") { pct = s.gpu.util ?? 0; main = `${pct}%`; sub = "GPU load"; }
  else if (metric === "cputemp") { pct = s.cpuTemp ?? 0; main = s.cpuTemp != null ? `${s.cpuTemp.toFixed(0)}°C` : "--°C"; sub = "CPU temp"; }
  else { pct = s.gpu.temp ?? 0; main = s.gpu.temp != null ? `${s.gpu.temp.toFixed(0)}°C` : "--°C"; sub = "GPU temp"; }

  const size = Math.min(40, Math.floor(112 / (main.length * 0.58)));
  const inner =
    `<text x="72" y="74" fill="#e8eaed" font-size="${size}" font-weight="bold" font-family="sans-serif" text-anchor="middle">${esc(main)}</text>` +
    `<text x="72" y="100" fill="#9aa0a6" font-size="13" font-family="sans-serif" text-anchor="middle">${esc(sub)}</text>` +
    bar(24, 114, 96, 10, pct, barColor(pct));
  return frame(inner, accent);
}

function titleFor(metric, s) {
  if (metric === "cpu") return `CPU ${s.cpu}%`;
  if (metric === "ram") return `RAM ${s.ram.usedGB.toFixed(1)}/${s.ram.totalGB.toFixed(0)}GB ${s.ram.pct}%`;
  if (metric === "gpu") return `GPU ${s.gpu.util ?? "--"}%`;
  if (metric === "cputemp") return `CPU ${s.cpuTemp != null ? s.cpuTemp.toFixed(0) + "°C" : "--°C"}`;
  if (metric === "gputemp") return `GPU ${s.gpu.temp != null ? s.gpu.temp.toFixed(0) + "°C" : "--°C"}`;
  return "SysStats";
}

// ---------- Stream Deck SDK v2 protocol ----------
let ws = null;
const instances = new Map(); // context -> metric

function send(obj) {
  if (ws && ws.readyState === 1) ws.send(JSON.stringify(obj));
}

function updateAll() {
  let s;
  try { s = readStats(); } catch (e) { console.error("[systemmonitor] read:", e.message); return; }
  for (const [ctx, metric] of instances) {
    // Title text goes to the SOFTWARE panel only (target 2); hardware gets an empty title
    // (target 1) so it never overlaps the SVG image.
    send({ event: "setTitle", context: ctx, payload: { title: titleFor(metric, s), target: 2, state: 0 } });
    send({ event: "setTitle", context: ctx, payload: { title: "", target: 1, state: 0 } });
    send({ event: "setImage", context: ctx, payload: { image: "data:image/svg+xml;base64," + Buffer.from(svgFor(metric, s)).toString("base64"), target: 0, state: 0 } });
  }
}

function handle(msg) {
  const { event, context, payload = {} } = msg;
  switch (event) {
    case "willAppear": {
      const metric = String(msg.action || payload.action || "").split(".").pop();
      instances.set(context, METRICS.has(metric) ? metric : "cpu");
      log("willAppear", context, instances.get(context));
      updateAll();
      break;
    }
    case "willDisappear":
      instances.delete(context);
      break;
    default:
      break; // keyDown/keyUp/didReceiveSettings/... — nothing to do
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
    log("registered", args.pluginUUID, "| sample:", JSON.stringify(readStats()));
    setInterval(updateAll, TICK_MS);
    updateAll();
  });
  ws.addEventListener("message", (e) => {
    let msg;
    try { msg = JSON.parse(e.data); } catch { return; }
    try { handle(msg); } catch (err) { console.error("[systemmonitor]", err); }
  });
  ws.addEventListener("close", () => process.exit(0)); // OpenDeck owns our lifetime
  ws.addEventListener("error", () => {});
}

connect();
