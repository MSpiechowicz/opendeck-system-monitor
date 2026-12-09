# opendeck-system-monitor

**SystemMonitor** — a plugin for [OpenDeck](https://github.com/nekename/OpenDeck) that shows live system stats on Stream Deck keys. Linux, zero dependencies (plain Node.js ≥ 22, reads only `/proc` + sysfs).

⬇️ **Download ready-to-install zip:** [`SystemMonitor.zip`](https://github.com/MSpiechowicz/opendeck-system-monitor/releases/latest/download/SystemMonitor.zip) (always the latest version; release notes and older versions are on the [Releases page](https://github.com/MSpiechowicz/opendeck-system-monitor/releases/latest)).

## What it shows

![all three styles for every key, during a load spike](docs/preview.gif)

There are five actions, one per metric: **CPU Usage**, **CPU Temp**, **GPU Usage**, **GPU Temp** and **RAM Usage**. Each key is animated at about 10 fps, and you choose its look in the key's settings panel:

| Style | What you see |
|---|---|
| 📈 **Sparkline** (default) | A big value over a scrolling chart of the last 60 s, with a pulsing dot on the live value. Spikes stay visible after they pass. |
| 🌊 **Liquid** | The tile fills with liquid up to the current value. The waves get choppier when the value changes fast. |
| 🌊📈 **Liquid history** | The liquid's surface follows the last 60 s, and the live edge ripples. |

The style is saved per key, so you can mix styles on one deck. **Use this style for all System Monitor keys** in the settings panel applies it to every key at once.

- **Colours:** each metric has its own accent colour (CPU cyan, CPU temp amber, GPU orange, GPU temp red, RAM green). In the liquid styles, temperatures shift towards red as they heat up.
- **Critical:** at ≥ 85 (% or °C) the tile turns red and pulses.
- **Values:** numbers move smoothly instead of jumping. RAM shows used GB and the % of the total.
- **Missing sensors:** a missing sensor shows `--°C`, and with no amdgpu driver the GPU keys show `--%`.

> **Upgrading from 1.x:** version 2.0.0 changed the plugin ID from `local.frogius.sysstats` to `io.github.mspiechowicz.systemmonitor`. Remove the old plugin in OpenDeck (or delete `~/.config/opendeck/plugins/local.frogius.sysstats.sdPlugin`), install 2.0.0 and put the keys on your deck again.

## Requirements

- Linux + OpenDeck ≥ 6.0
- Node.js ≥ 22 on the system (built-in WebSocket client; override the path with the `SYSSTATS_NODE` env var)
- optional: `amdgpu` driver (GPU load/temp) and a CPU sensor in `hwmon`/`thermal` (CPU temp)

## Installation

### Option A — from OpenDeck's plugin store (once listed)

The plugin is submitted to the [OpenAction plugin catalogue](https://github.com/OpenActionAPI/plugins). Once it is accepted, open **Plugins** in OpenDeck, search for **SystemMonitor** and click install.

### Option B — from the zip

1. Download [`SystemMonitor.zip`](https://github.com/MSpiechowicz/opendeck-system-monitor/releases/latest/download/SystemMonitor.zip) (always the latest release; see the [Releases page](https://github.com/MSpiechowicz/opendeck-system-monitor/releases/latest) for versions and notes).
2. In OpenDeck: **Plugins → Install from file** → pick the downloaded zip.
3. Add actions from the **System Monitor** category to your keys — done, no restart needed.

> The zip contains the `io.github.mspiechowicz.systemmonitor.sdPlugin/` folder at its root — that is the layout OpenDeck's zip extractor looks for. Don't unpack it manually when installing from file.

### Option C — from source (git clone)

```bash
# 1. Clone the repo and link the plugin into OpenDeck's plugins directory
git clone https://github.com/MSpiechowicz/opendeck-system-monitor.git
cd opendeck-system-monitor
ln -s "$PWD/io.github.mspiechowicz.systemmonitor.sdPlugin" ~/.config/opendeck/plugins/

# (instead of a symlink you can copy the folder:
#  cp -r io.github.mspiechowicz.systemmonitor.sdPlugin ~/.config/opendeck/plugins/ )

# 2. Restart OpenDeck
pkill -x opendeck || true
setsid opendeck >/dev/null 2>&1 &
```

> The folder is named `io.github.mspiechowicz.systemmonitor.sdPlugin` because that is the plugin UUID — OpenDeck requires the directory name to match the UUID from `manifest.json`, so even though the plugin is called „SystemMonitor”, the folder keeps the UUID name.

4. In OpenDeck, add actions from the **System Monitor** category (CPU Usage, RAM Usage, GPU Usage, CPU Temp, GPU Temp) to your keys — tiles refresh every 1 s.

## Releases (automatic)

Every push to `main` that changes the plugin folder (or `build-zip.sh`) triggers [`.github/workflows/release.yml`](.github/workflows/release.yml), which:

1. works out the next version with `tools/next-version.py` from the [Conventional Commits](https://www.conventionalcommits.org/) messages since the last tag: `fix:` and anything else bump the patch number, `feat:` bumps minor, and `type!:` or `BREAKING CHANGE` bumps major. If you raise `Version` in `manifest.json` yourself, that version is used as it is.
2. writes the version into `manifest.json` and commits it back to `main` (`chore(release): vX.Y.Z`),
3. builds `dist/SystemMonitor.zip` and publishes it as GitHub Release `vX.Y.Z`.

OpenDeck's plugin store installs the zip from the latest release, and the download link at the top of this README always points to it.

Local commands:

```bash
./build-zip.sh             # dist/SystemMonitor.zip (the version comes from manifest.json)
tools/make-icons.sh        # renders every icon SVG to PNG (1x + @2x) and docs/store-icon.png
python3 tools/next-version.py   # prints the version the next release would get
```

## How it works

`run.sh` launches `plugin.js` (Node, no `npm install`), which connects to OpenDeck over a local WebSocket using the Stream Deck SDK v2 protocol.

- **Sampling:** `plugin.js` reads `/proc` and sysfs once per second and keeps a 60 s history per metric.
- **Frames:** about 10 times per second it renders each key with `render.js` and sends the frame as an SVG (`setImage`). The renderer is a pure function of style, history and time. Unchanged frames are skipped.
- **Title:** the title goes to the software panel only (`setTitle` with target "software"), so it never overlaps the image on the physical key.

`node tools/preview.js` regenerates `docs/preview.gif` (needs rsvg-convert + ImageMagick).

## Repo layout

```
├── .github/workflows/release.yml  # auto version + zip + GitHub Release on push to main
├── build-zip.sh                   # packages the plugin into dist/SystemMonitor.zip
├── docs/store-icon.png            # icon for the plugin catalogue
├── tools/next-version.py          # next release version from Conventional Commits
├── tools/make-icons.sh            # SVG -> PNG icons
├── tools/preview.js               # renders docs/preview.gif (all styles, simulated load spike)
├── docs/preview.gif, styles.png   # README previews
└── io.github.mspiechowicz.systemmonitor.sdPlugin/
    ├── manifest.json      # plugin definition + 5 actions (UUID io.github.mspiechowicz.systemmonitor.*)
    ├── run.sh           # launcher: finds Node ≥ 22 and scrubs AppImage/Flatpak env
    ├── plugin.js        # /proc + sysfs reads, 60 s history, ~10 fps frame loop, SDK v2 protocol
    ├── render.js        # animated SVG frames: sparkline, liquid, liquid history
    ├── pi/inspector.html  # settings panel: animation style per key
    ├── icon.svg / icon.png  # plugin icon: usage bars + pulse line (+ @2x PNG)
    └── icons/           # action/key icons (SVG + PNG, tile style)
```

## License

See [LICENSE](LICENSE).
