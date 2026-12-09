// Renders docs/preview.gif: all five keys in all three styles, driven by simulated
// data that ramps up to critical and back. Needs rsvg-convert + ImageMagick.
// Usage: node tools/preview.js [workdir]
const fs = require("node:fs");
const os = require("node:os");
const path = require("node:path");
const { execFileSync } = require("node:child_process");
// The frames come from the plugin binary itself (cargo build --release first).
const BIN = path.join(__dirname, "..", "target", "release", "systemmonitor");
const STYLES = ["sparkline", "liquid", "liquidhistory"];
const renderMany = (jobs) =>
  execFileSync(BIN, ["--render-key"], { input: jobs.map((j) => JSON.stringify(j)).join("\n") + "\n" }).toString().trimEnd().split("\n");

const work = fs.mkdtempSync(path.join(process.argv[2] || os.tmpdir(), "sysmon-preview-"));
const IDS = ["cpu", "cputemp", "gpu", "gputemp", "ram"];
const FPS = 10, SECONDS = 12;
let seed = 7;
const rnd = () => ((seed = (seed * 1664525 + 1013904223) >>> 0) / 4294967296);

// Deterministic "workload": quiet, a burst to critical around 5-8 s, then cool down.
function target(id, sec) {
  const burst = sec > 5 && sec < 8.5;
  const n = (rnd() - 0.5) * 8;
  switch (id) {
    case "cpu": return Math.max(1, Math.min(100, (burst ? 92 : 12 + 8 * Math.sin(sec)) + n));
    case "gpu": return Math.max(1, Math.min(100, (burst ? 88 : 20 + 15 * Math.sin(sec * 0.7)) + n));
    case "cputemp": return (burst ? 60 + (sec - 5) * 10 : sec >= 8.5 ? Math.max(48, 95 - (sec - 8.5) * 12) : 48) + n / 4;
    case "gputemp": return (burst ? 55 + (sec - 5) * 11 : sec >= 8.5 ? Math.max(46, 93 - (sec - 8.5) * 12) : 46) + n / 4;
    default: return 26 + (burst ? (sec - 5) * 6 : sec >= 8.5 ? Math.max(0, 21 - (sec - 8.5) * 8) : 0) + n / 6;
  }
}

const series = {};
for (const id of IDS) {
  const hist = [];
  for (let i = 0; i < 60; i++) hist.push(target(id, -60 + i * 0.1 + 1));
  series[id] = { hist, disp: hist[59], v: hist[59], k: 0, totalGB: 62 };
}

const frames = [];
for (let f = 0; f < FPS * SECONDS; f++) {
  const t = f / FPS;
  if (f % FPS === 0) for (const id of IDS) { const s = series[id]; s.v = target(id, t); s.hist.push(s.v); s.hist.shift(); }
  for (const id of IDS) { const s = series[id]; s.k = (f % FPS) / FPS; s.disp += (s.v - s.disp) * 0.25; }
  const tiles = [];
  const jobs = [];
  for (const style of STYLES) for (const id of IDS) jobs.push({ style, metric: id, series: series[id], t });
  const svgs = renderMany(jobs);
  for (const [n, { style, metric: id }] of jobs.entries()) {
    const base = path.join(work, `${style}-${id}`);
    fs.writeFileSync(base + ".svg", svgs[n]);
    execFileSync("rsvg-convert", ["-w", "120", "-h", "120", base + ".svg", "-o", base + ".png"]);
    tiles.push(base + ".png");
  }
  const out = path.join(work, `f${String(f).padStart(4, "0")}.png`);
  execFileSync("magick", ["montage", ...tiles, "-tile", "5x3", "-geometry", "+6+6", "-background", "#0b0c0f", out]);
  frames.push(out);
}
fs.mkdirSync("docs", { recursive: true });
execFileSync("magick", ["-delay", "10", "-loop", "0", ...frames, "-fuzz", "2%", "-colors", "96", "-layers", "Optimize", "docs/preview.gif"]);
execFileSync("magick", [frames[20], "docs/styles.png"]);
console.log("wrote docs/preview.gif and docs/styles.png");
