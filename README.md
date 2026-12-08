# opendeck-system-monitor

**SystemMonitor** — a plugin for [OpenDeck](https://github.com/nekename/OpenDeck) that shows live system stats on Stream Deck keys. Linux, zero dependencies (plain Node.js ≥ 22, reads only `/proc` + sysfs).

⬇️ **Download ready-to-install zip:** [`SystemMonitor-v1.3.0.zip`](https://github.com/MSpiechowicz/opendeck-system-monitor/raw/main/dist/SystemMonitor-v1.3.0.zip) (12 KB — direct download link; the file itself is at [`dist/SystemMonitor-v1.3.0.zip`](https://github.com/MSpiechowicz/opendeck-system-monitor/blob/main/dist/SystemMonitor-v1.3.0.zip))

## What it shows

Each action is its own key tile with an accent colour, a big value, a sub-label and a utilisation bar:

| Action | Tile | Shows |
|---|---|---|
| CPU Usage | `3%` / `CPU load` (cyan) | CPU utilisation |
| RAM Usage | `12.8` / `21% of 62 GB` (green) | used RAM in GB + % |
| GPU Usage | `8%` / `GPU load` (orange) | GPU utilisation (amdgpu) |
| CPU Temp | `33°C` / `CPU temp` (amber) | CPU package temp (hwmon: k10temp/coretemp/…) |
| GPU Temp | `56°C` / `GPU temp` (red) | GPU edge temp (amdgpu) |

Bar colour: green < 60, amber < 85, red ≥ 85 (% or °C). Missing sensor → `--°C`; no amdgpu → GPU shows `--%`.

## Requirements

- Linux + OpenDeck ≥ 6.0
- Node.js ≥ 22 on the system (built-in WebSocket client; override the path with the `SYSSTATS_NODE` env var)
- optional: `amdgpu` driver (GPU load/temp) and a CPU sensor in `hwmon`/`thermal` (CPU temp)

## Installation

### Option A — from the zip (easiest)

1. Download [`dist/SystemMonitor-v1.3.0.zip`](https://github.com/MSpiechowicz/opendeck-system-monitor/raw/main/dist/SystemMonitor-v1.3.0.zip) (direct link at the top of this README, or the `dist/` folder → file → Download).
2. In OpenDeck: **Plugins → Install from file** → pick the downloaded zip.
3. Add actions from the **System Monitor** category to your keys — done, no restart needed.

> The zip contains the `local.frogius.sysstats.sdPlugin/` folder at its root — that is the layout OpenDeck's zip extractor looks for. Don't unpack it manually when installing from file.

### Option B — from source (git clone)

```bash
# 1. Clone the repo and link the plugin into OpenDeck's plugins directory
git clone https://github.com/MSpiechowicz/opendeck-system-monitor.git
cd opendeck-system-monitor
ln -s "$PWD/local.frogius.sysstats.sdPlugin" ~/.config/opendeck/plugins/

# (instead of a symlink you can copy the folder:
#  cp -r local.frogius.sysstats.sdPlugin ~/.config/opendeck/plugins/ )

# 2. Restart OpenDeck
pkill -x opendeck || true
setsid opendeck >/dev/null 2>&1 &
```

> The folder is named `local.frogius.sysstats.sdPlugin` because that is the plugin UUID — OpenDeck requires the directory name to match the UUID from `manifest.json`, so even though the plugin is called „SystemMonitor”, the folder keeps the UUID name.

4. In OpenDeck, add actions from the **System Monitor** category (CPU Usage, RAM Usage, GPU Usage, CPU Temp, GPU Temp) to your keys — tiles refresh every 1 s.

## Building the zip locally

After any plugin change:

```bash
./build-zip.sh   # creates dist/SystemMonitor-v<version-from-manifest>.zip
```

## How it works

`run.sh` launches `plugin.js` (Node, no `npm install`), which connects over a local WebSocket to OpenDeck (Stream Deck SDK v2 protocol) and sends each key's image as an SVG every second (`setImage`) plus the title in the software panel only (`setTitle`, target „software”, so it never overlaps the image on the physical key).

## Repo layout

```
├── build-zip.sh                             # packages the plugin into dist/SystemMonitor-v<version>.zip
├── dist/SystemMonitor-v1.3.0.zip            # ready to install: Plugins → Install from file
└── local.frogius.sysstats.sdPlugin/
    ├── manifest.json      # plugin definition + 5 actions (UUID local.frogius.sysstats.*)
    ├── run.sh           # launcher: finds Node ≥ 22 and scrubs AppImage/Flatpak env
    ├── plugin.js        # all logic: /proc + sysfs reads, SVG rendering, SDK v2 protocol
    ├── icon.svg         # plugin icon (tile with the SYS label)
    └── icons/           # action/key icons (SVG, tile style)
```

## License

See [LICENSE](LICENSE).
