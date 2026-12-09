// Animated key frames for SystemMonitor (144x144 SVG). Pure functions: the plugin
// keeps the data (60 s history + smoothed display value) and calls renderKey() ~10x/s.
//
// Styles (per key, chosen in the settings panel):
//   sparkline     — big value over a scrolling 60 s area chart with a pulsing live dot
//   liquid        — the tile fills with waves up to the current value
//   liquidhistory — the liquid's surface follows the last 60 s, rippling at the live end
//
// series = { hist: number[] (oldest..newest, 1 per second, null = no reading),
//            disp: smoothed current value (null = no reading), k: 0..1 progress to the
//            next sample (smooth scroll), totalGB: RAM size }

const BG = "#0d1117";
const TEXT = "#e8eaed";
const MUTED = "#9aa0a6";
const RED = "#ff5252";
const STYLES = ["sparkline", "liquid", "liquidhistory"];

const METRICS = {
  cpu: { label: "CPU", sub: "load", unit: "%", accent: "#4cc2ff", kind: "pct" },
  cputemp: { label: "CPU", sub: "temp", unit: "°C", accent: "#ffb020", kind: "temp" },
  gpu: { label: "GPU", sub: "load", unit: "%", accent: "#ff7847", kind: "pct" },
  gputemp: { label: "GPU", sub: "temp", unit: "°C", accent: "#ff5252", kind: "temp" },
  ram: { label: "RAM", sub: "used", unit: "GB", accent: "#3ddc84", kind: "ram" },
};

const clamp = (v, a, b) => Math.max(a, Math.min(b, v));
const f1 = (n) => Math.round(n * 10) / 10;
const isCrit = (v) => v != null && v >= 85; // % and °C share the thresholds
const fracOf = (m, v) => (v == null ? 0 : m.kind === "temp" ? clamp((v - 25) / 75, 0, 1) : clamp(v / 100, 0, 1));
const esc = (s) => String(s).replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;");

// Opaque colour = hex blended over the background (so nothing shows through borders).
function mix(hex, k, bg = BG) {
  const p = (h) => [1, 3, 5].map((i) => parseInt(h.slice(i, i + 2), 16));
  const a = p(hex), b = p(bg);
  return "#" + a.map((v, i) => Math.round(v * k + b[i] * (1 - k)).toString(16).padStart(2, "0")).join("");
}

// Temperatures shift towards red as they heat up; everything turns red when critical.
function liquidColor(m, v) {
  if (m.kind === "temp" && v != null) return v < 60 ? m.accent : v < 85 ? "#ff8a3d" : "#ff4040";
  return isCrit(v) ? RED : m.accent;
}

function valueText(m, v, totalGB) {
  if (v == null) return { main: "--", unit: m.unit, sub: `${m.label} ${m.sub}` };
  if (m.kind === "ram") {
    return { main: ((v / 100) * totalGB).toFixed(1), unit: "GB", sub: `${Math.round(v)}% of ${Math.round(totalGB)} GB` };
  }
  return { main: String(Math.round(v)), unit: m.unit, sub: `${m.label} ${m.sub}` };
}

const svgOpen = (defs) =>
  `<svg xmlns="http://www.w3.org/2000/svg" width="144" height="144" viewBox="0 0 144 144"><defs>${defs}</defs>` +
  `<rect width="144" height="144" rx="10" fill="${BG}"/>`;
const TILE = `x="9" y="9" width="126" height="126" rx="14"`;
const tileClip = (id) => `<clipPath id="${id}"><rect ${TILE}/></clipPath>`;

function critOverlay(t, v) {
  if (!isCrit(v)) return "";
  const p = (Math.sin(t * Math.PI * 2 * 1.3) + 1) / 2;
  return `<rect ${TILE} fill="${RED}" fill-opacity="${f1(0.06 + p * 0.16)}" stroke="${RED}" stroke-opacity="${f1(0.5 + p * 0.5)}" stroke-width="4"/>`;
}

// ---------- history geometry (shared by sparkline + liquid history) ----------
const XL = 4, XD = 127, XR = 140, YB = 142;

// Light moving average so 1 s sampling noise does not turn into a zigzag.
function smoothHist(h) {
  const v = h.map((x) => x ?? 0);
  return v.map((x, i) => (v[Math.max(0, i - 1)] + 2 * x + v[Math.min(v.length - 1, i + 1)]) / 4);
}

function historyPoints(m, s, yOf) {
  const n = s.hist.length;
  const step = (XD - XL) / (n - 3);
  const pts = smoothHist(s.hist).map((hv, i) => [XD - (n - 1 - i + s.k) * step, yOf(fracOf(m, hv))]);
  pts.push([XD, yOf(fracOf(m, s.disp))]);
  return pts.filter((p) => p[0] >= XL - step * 1.5);
}

// Smooth curve: quadratic segments through the midpoints of consecutive samples.
function curveD(pts) {
  let d = `M${f1(pts[0][0])},${f1(pts[0][1])}`;
  for (let i = 1; i < pts.length - 1; i++) {
    const mx = (pts[i][0] + pts[i + 1][0]) / 2, my = (pts[i][1] + pts[i + 1][1]) / 2;
    d += ` Q${f1(pts[i][0])},${f1(pts[i][1])} ${f1(mx)},${f1(my)}`;
  }
  const l = pts[pts.length - 1];
  return d + ` L${f1(l[0])},${f1(l[1])}`;
}

// How fast the value is moving (0..1) — drives wave choppiness.
function activity(s) {
  const n = s.hist.length;
  const a = s.hist[n - 1], b = s.hist[n - 2];
  return a == null || b == null ? 0 : clamp(Math.abs(a - b) / 15, 0, 1);
}

// ---------- style: sparkline ----------
function sparkline(m, s, t) {
  const v = s.disp;
  const color = isCrit(v) ? RED : m.accent;
  const pts = historyPoints(m, s, (fr) => 126 - fr * 56);
  const live = pts[pts.length - 1];
  const line = curveD(pts);
  const area = line + ` L${XR},${f1(live[1])} L${XR},${YB} L${f1(pts[0][0])},${YB} Z`;
  const ph = (t * 1.2) % 1;
  const vt = valueText(m, v, s.totalGB);
  const defs = tileClip("clip") +
    `<linearGradient id="g" x1="0" y1="0" x2="0" y2="1"><stop offset="0" stop-color="${color}" stop-opacity="0.5"/><stop offset="1" stop-color="${color}" stop-opacity="0.04"/></linearGradient>`;
  return svgOpen(defs) +
    `<rect ${TILE} fill="${color}" fill-opacity="0.05"/>` +
    `<g clip-path="url(#clip)"><path d="${area}" fill="url(#g)"/>` +
    `<path d="${line}" fill="none" stroke="${color}" stroke-width="2" stroke-linejoin="round" stroke-linecap="round"/></g>` +
    `<circle cx="${XD}" cy="${f1(live[1])}" r="${f1(2.5 + ph * 3.5)}" fill="${color}" fill-opacity="${f1(0.45 * (1 - ph))}"/>` +
    `<rect ${TILE} fill="none" stroke="${mix(color, 0.65)}" stroke-width="3"/>` +
    `<circle cx="${XD}" cy="${f1(live[1])}" r="2.6" fill="#ffffff"/>` +
    `<text x="20" y="34" font-family="sans-serif" font-size="13" font-weight="700" letter-spacing="1.5" fill="${color}">${m.kind === "ram" ? "RAM" : `${m.label} ${m.sub.toUpperCase()}`}</text>` +
    `<text x="20" y="74" font-family="sans-serif" font-weight="800" fill="${TEXT}"><tspan font-size="40">${esc(vt.main)}</tspan><tspan font-size="18" fill="${MUTED}" dx="3">${esc(vt.unit)}</tspan></text>` +
    (m.kind === "ram" && v != null ? `<text x="124" y="34" text-anchor="end" font-family="sans-serif" font-size="12" fill="${MUTED}">${Math.round(v)}%</text>` : "") +
    critOverlay(t, v) + `</svg>`;
}

// ---------- style: liquid ----------
function wave(y0, amp, wl, ph) {
  let d = "";
  for (let x = 6; x <= 138; x += 4) d += (d ? " L" : "M") + x + "," + f1(y0 + amp * Math.sin((x / wl) * Math.PI * 2 + ph));
  return d + " L138,140 L6,140 Z";
}

function liquidText(m, vt, valueY, subY) {
  return `<text x="72" y="${valueY}" text-anchor="middle" font-family="sans-serif" font-weight="800" fill="${TEXT}" stroke="${BG}" stroke-width="5" stroke-opacity="0.55" paint-order="stroke"><tspan font-size="40">${esc(vt.main)}</tspan><tspan font-size="18" dx="2">${esc(vt.unit)}</tspan></text>` +
    `<text x="72" y="${subY}" text-anchor="middle" font-family="sans-serif" font-size="13" font-weight="700" fill="${TEXT}" fill-opacity="0.85" stroke="${BG}" stroke-width="4" stroke-opacity="0.5" paint-order="stroke">${esc(vt.sub)}</text>`;
}

function liquid(m, s, t) {
  const v = s.disp;
  const y = 134 - fracOf(m, v) * 112;
  const amp = 2 + activity(s) * 5 + (isCrit(v) ? 2 : 0);
  const c = liquidColor(m, v);
  const defs = tileClip("clip") +
    `<linearGradient id="g" x1="0" y1="0" x2="0" y2="1"><stop offset="0" stop-color="${c}" stop-opacity="0.95"/><stop offset="1" stop-color="${c}" stop-opacity="0.35"/></linearGradient>`;
  return svgOpen(defs) +
    `<rect ${TILE} fill="${c}" fill-opacity="0.06"/>` +
    `<g clip-path="url(#clip)">` +
    `<path d="${wave(y - 2, amp * 0.8, 52, -t * 2.4 + 2)}" fill="${c}" fill-opacity="0.35"/>` +
    `<path d="${wave(y, amp, 40, t * 3)}" fill="url(#g)"/></g>` +
    `<rect ${TILE} fill="none" stroke="${mix(c, 0.9)}" stroke-width="3"/>` +
    liquidText(m, valueText(m, v, s.totalGB), 72, 96) +
    critOverlay(t, v) + `</svg>`;
}

// ---------- style: liquid history ----------
function liquidHistory(m, s, t) {
  const v = s.disp;
  const c = liquidColor(m, v);
  const amp = 1.2 + activity(s) * 3.5;
  const raw = historyPoints(m, s, (fr) => 132 - fr * 108);
  // Ripple grows towards the live end.
  const pts = raw.map(([x, y]) => [x, y + Math.sin(x / 9 + t * 4) * amp * clamp((x - 60) / 60, 0, 1)]);
  const live = pts[pts.length - 1];
  for (let x = XD + 4; x <= XR; x += 4) pts.push([x, live[1] + Math.sin(x / 9 + t * 4) * amp]);
  const close = ` L${XR},${YB} L${f1(pts[0][0])},${YB} Z`;
  const surface = curveD(pts);
  const back = curveD(pts.map(([x, y]) => [x, y - 3 + Math.sin(x / 13 - t * 3) * amp]));
  const defs = tileClip("clip") +
    `<linearGradient id="g" x1="0" y1="0" x2="0" y2="1"><stop offset="0" stop-color="${c}" stop-opacity="0.9"/><stop offset="1" stop-color="${c}" stop-opacity="0.3"/></linearGradient>`;
  return svgOpen(defs) +
    `<rect ${TILE} fill="${c}" fill-opacity="0.06"/>` +
    `<g clip-path="url(#clip)"><path d="${back}${close}" fill="${c}" fill-opacity="0.3"/><path d="${surface}${close}" fill="url(#g)"/>` +
    `<path d="${surface}" fill="none" stroke="#ffffff" stroke-opacity="0.35" stroke-width="1.5" stroke-linejoin="round"/></g>` +
    `<rect ${TILE} fill="none" stroke="${mix(c, 0.9)}" stroke-width="3"/>` +
    liquidText(m, valueText(m, v, s.totalGB), 64, 88) +
    critOverlay(t, v) + `</svg>`;
}

const RENDER = { sparkline, liquid, liquidhistory: liquidHistory };

function renderKey(style, metric, series, t) {
  const m = METRICS[metric] || METRICS.cpu;
  return (RENDER[style] || sparkline)(m, series, t);
}

module.exports = { renderKey, METRICS, STYLES, valueText };
