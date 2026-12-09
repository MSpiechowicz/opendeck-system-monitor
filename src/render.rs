//! Animated key frames for SystemMonitor (144x144 SVG). Pure functions: the plugin
//! keeps the data (60 s history + smoothed display value) and calls `render_key` ~10x/s.
//!
//! Styles (per key, chosen in the settings panel):
//!   sparkline     big value over a scrolling 60 s area chart with a pulsing live dot
//!   liquid        the tile fills with waves up to the current value
//!   liquidhistory the liquid's surface follows the last 60 s, rippling at the live end

use std::f64::consts::PI;

const BG: &str = "#0d1117";
const TEXT: &str = "#e8eaed";
const MUTED: &str = "#9aa0a6";
const RED: &str = "#ff5252";
pub const STYLES: [&str; 3] = ["sparkline", "liquid", "liquidhistory"];

#[derive(Clone, Copy, PartialEq, Eq)]
enum Kind {
	Pct,
	Temp,
	Ram,
}

pub struct Metric {
	label: &'static str,
	sub: &'static str,
	unit: &'static str,
	accent: &'static str,
	kind: Kind,
}

pub fn metric(id: &str) -> &'static Metric {
	const CPU: Metric = Metric { label: "CPU", sub: "load", unit: "%", accent: "#4cc2ff", kind: Kind::Pct };
	const CPUTEMP: Metric = Metric { label: "CPU", sub: "temp", unit: "°C", accent: "#ffb020", kind: Kind::Temp };
	const GPU: Metric = Metric { label: "GPU", sub: "load", unit: "%", accent: "#ff7847", kind: Kind::Pct };
	const GPUTEMP: Metric = Metric { label: "GPU", sub: "temp", unit: "°C", accent: "#ff5252", kind: Kind::Temp };
	const RAM: Metric = Metric { label: "RAM", sub: "used", unit: "GB", accent: "#3ddc84", kind: Kind::Ram };
	match id {
		"cputemp" => &CPUTEMP,
		"gpu" => &GPU,
		"gputemp" => &GPUTEMP,
		"ram" => &RAM,
		_ => &CPU,
	}
}

/// One metric's data: one sample per second (oldest..newest, None = no reading), the
/// smoothed current value, progress to the next sample (smooth scroll) and RAM size.
#[derive(Clone, Debug, Default)]
pub struct Series {
	pub hist: Vec<Option<f64>>,
	pub disp: Option<f64>,
	pub v: Option<f64>,
	pub k: f64,
	pub total_gb: f64,
}

/// Rounds half up (towards +inf), like JavaScript's Math.round.
pub fn js_round(x: f64) -> f64 {
	let f = x.floor();
	if x - f >= 0.5 { f + 1.0 } else { f }
}

/// Formats a number the way JavaScript prints it (shortest form, no "-0").
fn num(n: f64) -> String {
	if n == 0.0 { "0".into() } else { format!("{n}") }
}

fn f1(n: f64) -> String {
	num(js_round(n * 10.0) / 10.0)
}

/// JavaScript's `n.toFixed(1)` for n >= 0: an exact tie rounds up, not to even.
fn to_fixed1(n: f64) -> String {
	let t = n * 10.0;
	if t.fract() == 0.5 && n.mul_add(10.0, -t) == 0.0 {
		return format!("{:.1}", (t + 0.5) / 10.0);
	}
	format!("{n:.1}")
}

fn clamp(v: f64, a: f64, b: f64) -> f64 {
	a.max(b.min(v))
}

fn is_crit(v: Option<f64>) -> bool {
	v.is_some_and(|v| v >= 85.0) // % and °C share the thresholds
}

fn frac_of(m: &Metric, v: Option<f64>) -> f64 {
	match v {
		None => 0.0,
		Some(v) if m.kind == Kind::Temp => clamp((v - 25.0) / 75.0, 0.0, 1.0),
		Some(v) => clamp(v / 100.0, 0.0, 1.0),
	}
}

fn esc(s: &str) -> String {
	s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;")
}

/// Opaque colour = hex blended over the background (so nothing shows through borders).
fn mix(hex: &str, k: f64) -> String {
	let p = |h: &str, i: usize| u8::from_str_radix(&h[i..i + 2], 16).unwrap_or(0) as f64;
	let c = |i: usize| js_round(p(hex, i) * k + p(BG, i) * (1.0 - k)) as u8;
	format!("#{:02x}{:02x}{:02x}", c(1), c(3), c(5))
}

/// Temperatures shift towards red as they heat up; everything turns red when critical.
fn liquid_color(m: &Metric, v: Option<f64>) -> &'static str {
	if m.kind == Kind::Temp
		&& let Some(v) = v
	{
		return if v < 60.0 {
			m.accent
		} else if v < 85.0 {
			"#ff8a3d"
		} else {
			"#ff4040"
		};
	}
	if is_crit(v) { RED } else { m.accent }
}

pub struct ValueText {
	pub main: String,
	pub unit: &'static str,
	pub sub: String,
}

pub fn value_text(m: &Metric, v: Option<f64>, total_gb: f64) -> ValueText {
	let Some(v) = v else {
		return ValueText { main: "--".into(), unit: m.unit, sub: format!("{} {}", m.label, m.sub) };
	};
	if m.kind == Kind::Ram {
		return ValueText {
			main: to_fixed1((v / 100.0) * total_gb),
			unit: "GB",
			sub: format!("{}% of {} GB", js_round(v), js_round(total_gb)),
		};
	}
	ValueText { main: num(js_round(v)), unit: m.unit, sub: format!("{} {}", m.label, m.sub) }
}

fn svg_open(defs: &str) -> String {
	format!(
		r#"<svg xmlns="http://www.w3.org/2000/svg" width="144" height="144" viewBox="0 0 144 144"><defs>{defs}</defs><rect width="144" height="144" rx="10" fill="{BG}"/>"#
	)
}

const TILE: &str = r#"x="9" y="9" width="126" height="126" rx="14""#;

fn tile_clip(id: &str) -> String {
	format!(r#"<clipPath id="{id}"><rect {TILE}/></clipPath>"#)
}

fn crit_overlay(t: f64, v: Option<f64>) -> String {
	if !is_crit(v) {
		return String::new();
	}
	let p = ((t * PI * 2.0 * 1.3).sin() + 1.0) / 2.0;
	format!(
		r#"<rect {TILE} fill="{RED}" fill-opacity="{}" stroke="{RED}" stroke-opacity="{}" stroke-width="4"/>"#,
		f1(0.06 + p * 0.16),
		f1(0.5 + p * 0.5)
	)
}

// ---------- history geometry (shared by sparkline + liquid history) ----------
const XL: f64 = 4.0;
const XD: f64 = 127.0;
const XR: f64 = 140.0;
const YB: f64 = 142.0;

/// Light moving average so 1 s sampling noise does not turn into a zigzag.
fn smooth_hist(h: &[Option<f64>]) -> Vec<f64> {
	let v: Vec<f64> = h.iter().map(|x| x.unwrap_or(0.0)).collect();
	let n = v.len();
	(0..n).map(|i| (v[i.saturating_sub(1)] + 2.0 * v[i] + v[(i + 1).min(n - 1)]) / 4.0).collect()
}

fn history_points(m: &Metric, s: &Series, y_of: impl Fn(f64) -> f64) -> Vec<(f64, f64)> {
	let n = s.hist.len();
	let step = (XD - XL) / (n as f64 - 3.0);
	let mut pts: Vec<(f64, f64)> = smooth_hist(&s.hist)
		.iter()
		.enumerate()
		.map(|(i, &hv)| (XD - ((n - 1 - i) as f64 + s.k) * step, y_of(frac_of(m, Some(hv)))))
		.collect();
	pts.push((XD, y_of(frac_of(m, s.disp))));
	pts.retain(|p| p.0 >= XL - step * 1.5);
	pts
}

/// Smooth curve: quadratic segments through the midpoints of consecutive samples.
fn curve_d(pts: &[(f64, f64)]) -> String {
	let mut d = format!("M{},{}", f1(pts[0].0), f1(pts[0].1));
	for i in 1..pts.len().saturating_sub(1) {
		let (mx, my) = ((pts[i].0 + pts[i + 1].0) / 2.0, (pts[i].1 + pts[i + 1].1) / 2.0);
		d += &format!(" Q{},{} {},{}", f1(pts[i].0), f1(pts[i].1), f1(mx), f1(my));
	}
	let l = pts[pts.len() - 1];
	d + &format!(" L{},{}", f1(l.0), f1(l.1))
}

/// How fast the value is moving (0..1): drives wave choppiness.
fn activity(s: &Series) -> f64 {
	let n = s.hist.len();
	match (n.checked_sub(1).and_then(|i| s.hist[i]), n.checked_sub(2).and_then(|i| s.hist[i])) {
		(Some(a), Some(b)) => clamp((a - b).abs() / 15.0, 0.0, 1.0),
		_ => 0.0,
	}
}

fn gradient(c: &str, top: &str, bottom: &str) -> String {
	format!(
		r#"<linearGradient id="g" x1="0" y1="0" x2="0" y2="1"><stop offset="0" stop-color="{c}" stop-opacity="{top}"/><stop offset="1" stop-color="{c}" stop-opacity="{bottom}"/></linearGradient>"#
	)
}

// ---------- style: sparkline ----------
fn sparkline(m: &Metric, s: &Series, t: f64) -> String {
	let v = s.disp;
	let color = if is_crit(v) { RED } else { m.accent };
	let pts = history_points(m, s, |fr| 126.0 - fr * 56.0);
	let live = pts[pts.len() - 1];
	let line = curve_d(&pts);
	let area = format!("{line} L{},{} L{},{} L{},{} Z", num(XR), f1(live.1), num(XR), num(YB), f1(pts[0].0), num(YB));
	let ph = (t * 1.2) % 1.0;
	let vt = value_text(m, v, s.total_gb);
	let defs = tile_clip("clip") + &gradient(color, "0.5", "0.04");
	let title = if m.kind == Kind::Ram { "RAM".to_string() } else { format!("{} {}", m.label, m.sub.to_uppercase()) };
	let pct = match v {
		Some(v) if m.kind == Kind::Ram => format!(
			r#"<text x="124" y="34" text-anchor="end" font-family="sans-serif" font-size="12" fill="{MUTED}">{}%</text>"#,
			js_round(v)
		),
		_ => String::new(),
	};
	format!(
		concat!(
			r#"{open}<rect {tile} fill="{color}" fill-opacity="0.05"/>"#,
			r#"<g clip-path="url(#clip)"><path d="{area}" fill="url(#g)"/>"#,
			r#"<path d="{line}" fill="none" stroke="{color}" stroke-width="2" stroke-linejoin="round" stroke-linecap="round"/></g>"#,
			r#"<circle cx="{xd}" cy="{ly}" r="{pr}" fill="{color}" fill-opacity="{po}"/>"#,
			r#"<rect {tile} fill="none" stroke="{border}" stroke-width="3"/>"#,
			r##"<circle cx="{xd}" cy="{ly}" r="2.6" fill="#ffffff"/>"##,
			r#"<text x="20" y="34" font-family="sans-serif" font-size="13" font-weight="700" letter-spacing="1.5" fill="{color}">{title}</text>"#,
			r#"<text x="20" y="74" font-family="sans-serif" font-weight="800" fill="{text}"><tspan font-size="40">{main}</tspan><tspan font-size="18" fill="{muted}" dx="3">{unit}</tspan></text>"#,
			"{pct}{crit}</svg>"
		),
		open = svg_open(&defs),
		tile = TILE,
		xd = num(XD),
		ly = f1(live.1),
		pr = f1(2.5 + ph * 3.5),
		po = f1(0.45 * (1.0 - ph)),
		border = mix(color, 0.65),
		text = TEXT,
		muted = MUTED,
		main = esc(&vt.main),
		unit = esc(vt.unit),
		crit = crit_overlay(t, v),
		color = color,
		area = area,
		line = line,
		title = title,
		pct = pct,
	)
}

// ---------- style: liquid ----------
fn wave(y0: f64, amp: f64, wl: f64, ph: f64) -> String {
	let mut d = String::new();
	let mut x = 6;
	while x <= 138 {
		d += &format!("{}{},{}", if d.is_empty() { "M" } else { " L" }, x, f1(y0 + amp * ((x as f64 / wl) * PI * 2.0 + ph).sin()));
		x += 4;
	}
	d + " L138,140 L6,140 Z"
}

fn liquid_text(vt: &ValueText, value_y: i32, sub_y: i32) -> String {
	format!(
		concat!(
			r#"<text x="72" y="{vy}" text-anchor="middle" font-family="sans-serif" font-weight="800" fill="{text}" stroke="{bg}" stroke-width="5" stroke-opacity="0.55" paint-order="stroke"><tspan font-size="40">{main}</tspan><tspan font-size="18" dx="2">{unit}</tspan></text>"#,
			r#"<text x="72" y="{sy}" text-anchor="middle" font-family="sans-serif" font-size="13" font-weight="700" fill="{text}" fill-opacity="0.85" stroke="{bg}" stroke-width="4" stroke-opacity="0.5" paint-order="stroke">{sub}</text>"#
		),
		vy = value_y,
		sy = sub_y,
		text = TEXT,
		bg = BG,
		main = esc(&vt.main),
		unit = esc(vt.unit),
		sub = esc(&vt.sub)
	)
}

fn liquid(m: &Metric, s: &Series, t: f64) -> String {
	let v = s.disp;
	let y = 134.0 - frac_of(m, v) * 112.0;
	let amp = 2.0 + activity(s) * 5.0 + if is_crit(v) { 2.0 } else { 0.0 };
	let c = liquid_color(m, v);
	let defs = tile_clip("clip") + &gradient(c, "0.95", "0.35");
	format!(
		r#"{}<rect {TILE} fill="{c}" fill-opacity="0.06"/><g clip-path="url(#clip)"><path d="{}" fill="{c}" fill-opacity="0.35"/><path d="{}" fill="url(#g)"/></g><rect {TILE} fill="none" stroke="{}" stroke-width="3"/>{}{}</svg>"#,
		svg_open(&defs),
		wave(y - 2.0, amp * 0.8, 52.0, -t * 2.4 + 2.0),
		wave(y, amp, 40.0, t * 3.0),
		mix(c, 0.9),
		liquid_text(&value_text(m, v, s.total_gb), 72, 96),
		crit_overlay(t, v)
	)
}

// ---------- style: liquid history ----------
fn liquid_history(m: &Metric, s: &Series, t: f64) -> String {
	let v = s.disp;
	let c = liquid_color(m, v);
	let amp = 1.2 + activity(s) * 3.5;
	let raw = history_points(m, s, |fr| 132.0 - fr * 108.0);
	// Ripple grows towards the live end.
	let mut pts: Vec<(f64, f64)> =
		raw.iter().map(|&(x, y)| (x, y + (x / 9.0 + t * 4.0).sin() * amp * clamp((x - 60.0) / 60.0, 0.0, 1.0))).collect();
	let live = pts[pts.len() - 1];
	let mut x = XD + 4.0;
	while x <= XR {
		pts.push((x, live.1 + (x / 9.0 + t * 4.0).sin() * amp));
		x += 4.0;
	}
	let close = format!(" L{},{} L{},{} Z", num(XR), num(YB), f1(pts[0].0), num(YB));
	let surface = curve_d(&pts);
	let back = curve_d(&pts.iter().map(|&(x, y)| (x, y - 3.0 + (x / 13.0 - t * 3.0).sin() * amp)).collect::<Vec<_>>());
	let defs = tile_clip("clip") + &gradient(c, "0.9", "0.3");
	format!(
		r##"{}<rect {TILE} fill="{c}" fill-opacity="0.06"/><g clip-path="url(#clip)"><path d="{back}{close}" fill="{c}" fill-opacity="0.3"/><path d="{surface}{close}" fill="url(#g)"/><path d="{surface}" fill="none" stroke="#ffffff" stroke-opacity="0.35" stroke-width="1.5" stroke-linejoin="round"/></g><rect {TILE} fill="none" stroke="{}" stroke-width="3"/>{}{}</svg>"##,
		svg_open(&defs),
		mix(c, 0.9),
		liquid_text(&value_text(m, v, s.total_gb), 64, 88),
		crit_overlay(t, v)
	)
}

pub fn render_key(style: &str, metric_id: &str, s: &Series, t: f64) -> String {
	let m = metric(metric_id);
	match style {
		"liquid" => liquid(m, s, t),
		"liquidhistory" => liquid_history(m, s, t),
		_ => sparkline(m, s, t),
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn to_fixed_like_javascript() {
		assert_eq!(to_fixed1(0.25), "0.3"); // exact tie: JS rounds up
		assert_eq!(to_fixed1(0.15), "0.1"); // 0.1499.. really
		assert_eq!(to_fixed1(12.04), "12.0");
		assert_eq!(to_fixed1(31.98), "32.0");
	}

	#[test]
	fn mixes_over_background() {
		assert_eq!(mix("#ffffff", 0.0), BG);
		assert_eq!(mix("#4cc2ff", 1.0), "#4cc2ff");
	}
}
