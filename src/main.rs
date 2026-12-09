//! SystemMonitor for OpenDeck: live CPU / RAM / GPU utilisation + CPU / GPU temperature
//! on deck keys. Reads /proc + hwmon + amdgpu sysfs only.
//!
//! Each key is animated at ~10 fps in one of three styles, chosen per key in the
//! settings panel (see render.rs): sparkline (default), liquid, liquid history.
//! Built on the OpenAction API crate. Frames are SVGs pushed with setImage.

mod render;
mod stats;

use std::collections::HashMap;
use std::sync::{LazyLock, Mutex, MutexGuard};
use std::time::Duration;

use openaction::{Action, Instance, OpenActionResult, async_trait, get_instance, run};
use serde_json::{Value, json};

use render::{STYLES, Series};

const METRICS: [&str; 5] = ["cpu", "ram", "gpu", "cputemp", "gputemp"];
const HIST: usize = 60; // one sample per second, 60 s kept for the charts
const SAMPLE: Duration = Duration::from_millis(1000);
const FRAME: Duration = Duration::from_millis(100); // ~10 fps animation

struct Key {
	metric: &'static str,
	style: &'static str,
	last_svg: String,
}

#[derive(Default)]
struct State {
	series: HashMap<&'static str, Series>,
	sampled: bool,
	last_sample_at: f64,
	keys: HashMap<String, Key>,
}

/// Locked only briefly, never across an await.
static STATE: LazyLock<Mutex<State>> = LazyLock::new(Default::default);

fn state() -> MutexGuard<'static, State> {
	STATE.lock().unwrap_or_else(|e| e.into_inner())
}

fn now_ms() -> f64 {
	std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis() as f64).unwrap_or(0.0)
}

fn clean_style(s: Option<&str>) -> &'static str {
	STYLES.iter().copied().find(|x| Some(*x) == s).unwrap_or("sparkline")
}

fn metric_of(action_uuid: &str) -> &'static str {
	let last = action_uuid.rsplit('.').next().unwrap_or("");
	METRICS.iter().copied().find(|m| *m == last).unwrap_or("cpu")
}

/// Takes one sample of every metric into the 60 s history.
fn sample(reader: &mut stats::Reader) {
	let st = reader.read();
	let finite = |v: Option<f64>| v.filter(|v| v.is_finite());
	let vals = [
		("cpu", Some(st.cpu)),
		("cputemp", finite(st.cpu_temp)),
		("gpu", finite(st.gpu_util)),
		("gputemp", finite(st.gpu_temp)),
		("ram", Some(st.ram_pct)),
	];
	let mut state = state();
	state.sampled = true;
	state.last_sample_at = now_ms();
	for (id, v) in vals {
		let s = state.series.entry(id).or_default();
		s.v = v;
		if s.hist.is_empty() {
			s.hist = vec![v; HIST];
		}
		s.hist.push(v);
		if s.hist.len() > HIST {
			s.hist.remove(0);
		}
		if s.disp.is_none() || v.is_none() {
			s.disp = v;
		}
		s.total_gb = st.ram_total_gb;
	}
}

/// The next frame of every key that changed.
fn frames() -> Vec<(String, String)> {
	let mut st = state();
	if !st.sampled {
		return vec![];
	}
	let k = ((now_ms() - st.last_sample_at) / 1000.0).clamp(0.0, 1.0);
	for s in st.series.values_mut() {
		s.k = k;
		if let (Some(v), Some(d)) = (s.v, s.disp) {
			s.disp = Some(d + (v - d) * 0.25);
		}
	}
	let t = now_ms() / 1000.0;
	let State { series, keys, .. } = &mut *st;
	keys.iter_mut()
		.filter_map(|(ctx, key)| {
			let svg = render::render_key(key.style, key.metric, series.get(key.metric)?, t);
			if svg == key.last_svg {
				return None;
			}
			key.last_svg = svg.clone();
			Some((ctx.clone(), format!("data:image/svg+xml;base64,{}", base64(svg.as_bytes()))))
		})
		.collect()
}

/// Sets a key's style, saves it and tells its settings panel.
async fn set_style(context: String, style: Option<&str>) -> OpenActionResult<()> {
	let style = clean_style(style);
	let found = state().keys.get_mut(&context).map(|k| {
		k.style = style;
		k.last_svg.clear();
	});
	if found.is_some()
		&& let Some(instance) = get_instance(context).await
	{
		instance.set_settings(&json!({ "style": style })).await?;
		instance.send_to_property_inspector(json!({ "type": "state", "style": style })).await?;
	}
	Ok(())
}

struct Handler;

impl Handler {
	async fn will_appear(&self, instance: &Instance, settings: &Value) -> OpenActionResult<()> {
		let key = Key {
			metric: metric_of(&instance.action_uuid),
			style: clean_style(settings["style"].as_str()),
			last_svg: String::new(),
		};
		state().keys.insert(instance.instance_id.clone(), key);
		// The value is drawn in the image; an OpenDeck title would overlap it.
		instance.set_title(Some(""), Some(0)).await
	}

	async fn will_disappear(&self, instance: &Instance) -> OpenActionResult<()> {
		state().keys.remove(&instance.instance_id);
		Ok(())
	}

	async fn did_receive_settings(&self, instance: &Instance, settings: &Value) -> OpenActionResult<()> {
		if let Some(k) = state().keys.get_mut(&instance.instance_id) {
			k.style = clean_style(settings["style"].as_str());
			k.last_svg.clear();
		}
		Ok(())
	}

	async fn property_inspector_did_appear(&self, instance: &Instance) -> OpenActionResult<()> {
		let style = state().keys.get(&instance.instance_id).map(|k| k.style);
		if let Some(style) = style {
			instance.send_to_property_inspector(json!({ "type": "state", "style": style })).await?;
		}
		Ok(())
	}

	async fn send_to_plugin(&self, instance: &Instance, payload: &Value) -> OpenActionResult<()> {
		let style = payload["style"].as_str();
		match payload["type"].as_str() {
			Some("setStyle") => set_style(instance.instance_id.clone(), style).await?,
			Some("applyAll") => {
				let all: Vec<String> = state().keys.keys().cloned().collect();
				for ctx in all {
					set_style(ctx, style).await?;
				}
			}
			_ => {}
		}
		Ok(())
	}
}

static HANDLER: Handler = Handler;

/// One Action type per manifest UUID, all handled the same way.
macro_rules! actions {
	($($ty:ident = $uuid:literal),* $(,)?) => {
		$(
			struct $ty;
			#[async_trait]
			impl Action for $ty {
				const UUID: &'static str = $uuid;
				type Settings = Value;
				async fn will_appear(&self, i: &Instance, s: &Value) -> OpenActionResult<()> { HANDLER.will_appear(i, s).await }
				async fn will_disappear(&self, i: &Instance, _: &Value) -> OpenActionResult<()> { HANDLER.will_disappear(i).await }
				async fn did_receive_settings(&self, i: &Instance, s: &Value) -> OpenActionResult<()> { HANDLER.did_receive_settings(i, s).await }
				async fn property_inspector_did_appear(&self, i: &Instance, _: &Value) -> OpenActionResult<()> { HANDLER.property_inspector_did_appear(i).await }
				async fn send_to_plugin(&self, i: &Instance, _: &Value, p: &Value) -> OpenActionResult<()> { HANDLER.send_to_plugin(i, p).await }
			}
		)*
		async fn register_actions() { $(openaction::register_action($ty).await;)* }
	};
}

actions! {
	Cpu = "io.github.mspiechowicz.systemmonitor.cpu",
	CpuTemp = "io.github.mspiechowicz.systemmonitor.cputemp",
	Gpu = "io.github.mspiechowicz.systemmonitor.gpu",
	GpuTemp = "io.github.mspiechowicz.systemmonitor.gputemp",
	Ram = "io.github.mspiechowicz.systemmonitor.ram",
}

async fn sample_loop() {
	let mut reader = stats::Reader::default();
	let mut timer = tokio::time::interval(SAMPLE);
	loop {
		timer.tick().await;
		sample(&mut reader);
	}
}

async fn frame_loop() {
	let mut timer = tokio::time::interval(FRAME);
	timer.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
	loop {
		timer.tick().await;
		for (ctx, image) in frames() {
			if let Some(instance) = get_instance(ctx).await
				&& let Err(e) = instance.set_image(Some(image), Some(0)).await
			{
				log::error!("setImage: {e}");
			}
		}
	}
}

fn base64(data: &[u8]) -> String {
	const T: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
	let mut out = String::with_capacity(data.len().div_ceil(3) * 4);
	for c in data.chunks(3) {
		let n = (c[0] as u32) << 16 | (*c.get(1).unwrap_or(&0) as u32) << 8 | *c.get(2).unwrap_or(&0) as u32;
		out.push(T[(n >> 18) as usize & 63] as char);
		out.push(T[(n >> 12) as usize & 63] as char);
		out.push(if c.len() > 1 { T[(n >> 6) as usize & 63] as char } else { '=' });
		out.push(if c.len() > 2 { T[n as usize & 63] as char } else { '=' });
	}
	out
}

struct StderrLog;
impl log::Log for StderrLog {
	fn enabled(&self, m: &log::Metadata) -> bool {
		m.level() <= log::Level::Warn
	}
	fn log(&self, r: &log::Record) {
		if self.enabled(r.metadata()) {
			eprintln!("[systemmonitor] {}: {}", r.level(), r.args());
		}
	}
	fn flush(&self) {}
}

/// Developer commands for tools/ and tests; OpenDeck never passes these.
///   --render-key  reads JSON lines {"style", "metric", "series": {...}, "t"}, prints SVGs
///   --stats       prints one reading of every sensor
fn dev_command(args: &[String]) -> bool {
	use std::io::{BufRead, Write};
	match args.get(1).map(String::as_str) {
		Some("--render-key") => {
			let out = &mut std::io::stdout().lock();
			for line in std::io::stdin().lock().lines().map_while(Result::ok) {
				let v: Value = serde_json::from_str(&line).unwrap_or_default();
				let s = &v["series"];
				let series = Series {
					hist: s["hist"].as_array().map(|h| h.iter().map(Value::as_f64).collect()).unwrap_or_default(),
					disp: s["disp"].as_f64(),
					v: s["v"].as_f64(),
					k: s["k"].as_f64().unwrap_or(0.0),
					total_gb: s["totalGB"].as_f64().unwrap_or(0.0),
				};
				let svg = render::render_key(v["style"].as_str().unwrap_or(""), v["metric"].as_str().unwrap_or(""), &series, v["t"].as_f64().unwrap_or(0.0));
				let _ = writeln!(out, "{svg}");
			}
			true
		}
		Some("--stats") => {
			let mut r = stats::Reader::default();
			r.read();
			std::thread::sleep(Duration::from_millis(500));
			let s = r.read();
			println!(
				"{}",
				json!({ "cpu": s.cpu, "cpuTemp": s.cpu_temp, "ram": s.ram_pct, "ramTotalGB": s.ram_total_gb, "gpu": s.gpu_util, "gpuTemp": s.gpu_temp })
			);
			true
		}
		_ => false,
	}
}

fn main() {
	let args: Vec<String> = std::env::args().collect();
	if dev_command(&args) {
		return;
	}
	let _ = log::set_logger(&StderrLog).map(|()| log::set_max_level(log::LevelFilter::Warn));
	tokio::runtime::Builder::new_current_thread().enable_all().build().expect("runtime").block_on(async {
		register_actions().await;
		tokio::spawn(sample_loop());
		tokio::spawn(frame_loop());
		// OpenDeck owns our lifetime: run() returns when it closes the connection.
		if let Err(e) = run(args).await {
			log::error!("{e}");
			std::process::exit(1);
		}
	});
}
