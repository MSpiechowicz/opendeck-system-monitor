//! Reads CPU, RAM and GPU usage and the CPU / GPU temperature from /proc, hwmon and the
//! amdgpu sysfs files. No sensor = None, never an error.

use std::fs;
use std::path::{Path, PathBuf};

fn read(path: impl AsRef<Path>) -> Option<String> {
	fs::read_to_string(path).ok()
}

fn read_num(path: impl AsRef<Path>) -> Option<f64> {
	read(path)?.trim().parse().ok()
}

/// Names in a sysfs class folder that are `prefix` followed by digits, in directory order.
fn numbered(dir: &str, prefix: &str) -> Vec<String> {
	let Ok(entries) = fs::read_dir(dir) else { return vec![] };
	entries
		.filter_map(|e| e.ok()?.file_name().into_string().ok())
		.filter(|n| n.strip_prefix(prefix).is_some_and(|d| !d.is_empty() && d.bytes().all(|b| b.is_ascii_digit())))
		.collect()
}

pub struct Stats {
	pub cpu: f64,
	pub cpu_temp: Option<f64>,
	/// used RAM in % and the total in GB
	pub ram_pct: f64,
	pub ram_total_gb: f64,
	pub gpu_util: Option<f64>,
	pub gpu_temp: Option<f64>,
}

#[derive(Default)]
pub struct Reader {
	last_cpu: Option<(f64, f64)>,          // (idle, total) jiffies
	cpu_sensor: Option<Option<PathBuf>>,   // None = not looked yet
	gpu_dev: Option<PathBuf>,
}

impl Reader {
	/// CPU load since the last call, in whole %.
	fn cpu_pct(&mut self) -> f64 {
		let Some(stat) = read("/proc/stat") else { return 0.0 };
		let f: Vec<f64> = stat.lines().next().unwrap_or("").split_whitespace().skip(1).map(|x| x.parse().unwrap_or(0.0)).collect();
		let idle = f.get(3).unwrap_or(&0.0) + f.get(4).unwrap_or(&0.0);
		let total: f64 = f.iter().sum();
		let mut pct = 0.0;
		if let Some((last_idle, last_total)) = self.last_cpu {
			let (dt, di) = (total - last_total, idle - last_idle);
			if dt > 0.0 {
				pct = crate::render::js_round(((1.0 - di / dt) * 100.0).clamp(0.0, 100.0));
			}
		}
		self.last_cpu = Some((idle, total));
		pct
	}

	/// CPU package temperature from hwmon (k10temp / coretemp / cpu_thermal / zenpower),
	/// falling back to a matching thermal zone. °C, or None when no sensor exists.
	fn cpu_temp(&mut self) -> Option<f64> {
		let sensor = self.cpu_sensor.get_or_insert_with(|| {
			const HWMON: [&str; 6] = ["k10temp", "coretemp", "cpu_thermal", "x86_pkg_temp", "zenpower", "k8temp"];
			for h in numbered("/sys/class/hwmon", "hwmon") {
				let Some(name) = read(format!("/sys/class/hwmon/{h}/name")) else { continue };
				if HWMON.contains(&name.trim()) {
					return Some(PathBuf::from(format!("/sys/class/hwmon/{h}/temp1_input")));
				}
			}
			const ZONES: [&str; 5] = ["x86_pkg_temp", "cpu_thermal", "k10temp", "k8temp", "zenpower"];
			for z in numbered("/sys/class/thermal", "thermal_zone") {
				let Some(kind) = read(format!("/sys/class/thermal/{z}/type")) else { continue };
				if ZONES.iter().any(|t| kind.contains(t)) {
					return Some(PathBuf::from(format!("/sys/class/thermal/{z}/temp")));
				}
			}
			None
		});
		Some(read_num(sensor.as_ref()?)? / 1000.0)
	}

	/// The amdgpu card with the most VRAM (the discrete one next to an iGPU).
	fn gpu_dev(&mut self) -> &Path {
		self.gpu_dev.get_or_insert_with(|| {
			let mut best: Option<(f64, PathBuf)> = None;
			for card in numbered("/sys/class/drm", "card") {
				let dev = PathBuf::from(format!("/sys/class/drm/{card}/device"));
				let Ok(driver) = fs::read_link(dev.join("driver")) else { continue };
				if !driver.to_string_lossy().contains("amdgpu") {
					continue;
				}
				let Some(vram) = read_num(dev.join("mem_info_vram_total")) else { continue };
				if best.as_ref().is_none_or(|(b, _)| vram > *b) {
					best = Some((vram, dev));
				}
			}
			best.map(|b| b.1).unwrap_or_else(|| PathBuf::from("/sys/class/drm/card0/device"))
		})
	}

	pub fn read(&mut self) -> Stats {
		let cpu = self.cpu_pct();
		let cpu_temp = self.cpu_temp();
		let mem = read("/proc/meminfo").unwrap_or_default();
		let get = |key: &str| {
			mem.lines()
				.find_map(|l| l.strip_prefix(key)?.strip_prefix(':')?.split_whitespace().next()?.parse::<f64>().ok())
				.unwrap_or(0.0)
		};
		let (total, avail) = (get("MemTotal"), get("MemAvailable")); // kB
		let used = total - avail;
		let dev = self.gpu_dev().to_path_buf();
		let gpu_util = read_num(dev.join("gpu_busy_percent"));
		let gpu_temp = fs::read_dir(dev.join("hwmon"))
			.ok()
			.and_then(|_| numbered(&dev.join("hwmon").to_string_lossy(), "hwmon").into_iter().next())
			.and_then(|hw| read_num(dev.join("hwmon").join(hw).join("temp1_input")))
			.map(|t| t / 1000.0); // edge °C
		Stats {
			cpu,
			cpu_temp,
			ram_pct: crate::render::js_round((used / total) * 100.0),
			ram_total_gb: total / 1048576.0,
			gpu_util,
			gpu_temp,
		}
	}
}
