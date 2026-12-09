# opendeck-system-monitor

**System Monitor** — a plugin for [OpenDeck](https://github.com/nekename/OpenDeck) that shows live system stats on Stream Deck keys. Linux, a small native binary built on the [OpenAction API Rust crate](https://github.com/OpenActionAPI/rust): nothing else to install, reads only `/proc` + sysfs.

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

- Linux (x86_64 or aarch64, glibc ≥ 2.35) + OpenDeck ≥ 6.0
- optional: `amdgpu` driver (GPU load/temp) and a CPU sensor in `hwmon`/`thermal` (CPU temp)

## Installation

### Option A — from OpenDeck's plugin store (once listed)

The plugin is submitted to the [OpenAction plugin catalogue](https://github.com/OpenActionAPI/plugins). Once it is accepted, open **Plugins** in OpenDeck, search for **System Monitor** and click install.

### Option B — from the zip

1. Download [`SystemMonitor.zip`](https://github.com/MSpiechowicz/opendeck-system-monitor/releases/latest/download/SystemMonitor.zip) (always the latest release; see the [Releases page](https://github.com/MSpiechowicz/opendeck-system-monitor/releases/latest) for versions and notes).
2. In OpenDeck: **Plugins → Install from file** → pick the downloaded zip.
3. Add actions from the **System Monitor** category to your keys — done, no restart needed.

> The zip contains the `io.github.mspiechowicz.systemmonitor.sdPlugin/` folder at its root — that is the layout OpenDeck's zip extractor looks for. Don't unpack it manually when installing from file.

### Option C — from source (git clone)

Needs a Rust toolchain ([rustup](https://rustup.rs)).

```bash
# 1. Clone the repo, build the binary into the plugin folder and link it into OpenDeck
git clone https://github.com/MSpiechowicz/opendeck-system-monitor.git
cd opendeck-system-monitor
./build-zip.sh   # builds the binary and copies it into the plugin folder
ln -s "$PWD/io.github.mspiechowicz.systemmonitor.sdPlugin" ~/.config/opendeck/plugins/

# (instead of a symlink you can copy the folder:
#  cp -r io.github.mspiechowicz.systemmonitor.sdPlugin ~/.config/opendeck/plugins/ )

# 2. Restart OpenDeck
pkill -x opendeck || true
setsid opendeck >/dev/null 2>&1 &
```

> The folder is named `io.github.mspiechowicz.systemmonitor.sdPlugin` because that is the plugin UUID — OpenDeck requires the directory name to match the UUID from `manifest.json`, so even though the plugin is called „System Monitor”, the folder keeps the UUID name.

4. In OpenDeck, add actions from the **System Monitor** category (CPU Usage, RAM Usage, GPU Usage, CPU Temp, GPU Temp) to your keys — tiles refresh every 1 s.

## Releases (automatic)

Every push to `main` that changes the plugin folder, the Rust sources (`src/`, `Cargo.*`) or `build-zip.sh` triggers [`.github/workflows/release.yml`](.github/workflows/release.yml), which:

1. runs the tests and builds the binary for x86_64 and aarch64 Linux,
2. works out the next version with `tools/next-version.py` from the [Conventional Commits](https://www.conventionalcommits.org/) messages since the last tag: `fix:` and anything else bump the patch number, `feat:` bumps minor, and `type!:` or `BREAKING CHANGE` bumps major. If you raise `Version` in `manifest.json` yourself, that version is used as it is.
3. writes the version into `manifest.json` and commits it back to `main` (`chore(release): vX.Y.Z`),
4. builds `dist/SystemMonitor.zip` and publishes it as GitHub Release `vX.Y.Z`.

OpenDeck's plugin store installs the zip from the latest release, and the download link at the top of this README always points to it.

Local commands:

```bash
cargo test --release       # unit tests + a protocol test that plays OpenDeck against the binary
./build-zip.sh             # builds the binary, then dist/SystemMonitor.zip (version from manifest.json)
target/release/systemmonitor --stats   # one reading of every sensor
tools/make-icons.sh        # renders every icon SVG to PNG (1x + @2x) and docs/store-icon.png
python3 tools/next-version.py   # prints the version the next release would get
```

## How it works

The plugin is a Rust binary built on the [`openaction`](https://crates.io/crates/openaction) crate, which handles the OpenAction WebSocket protocol.

- **Sampling:** `src/stats.rs` reads `/proc` and sysfs once per second, and `src/main.rs` keeps a 60 s history per metric.
- **Frames:** about 10 times per second it renders each key with `src/render.rs` and sends the frame as an SVG (`setImage`). The renderer is a pure function of style, history and time. Unchanged frames are skipped.
- **Title:** the value is drawn in the image, so the OpenDeck title is kept empty.

`node tools/preview.js` regenerates `docs/preview.gif` with the release binary (needs rsvg-convert + ImageMagick).

## Repo layout

```
├── .github/workflows/release.yml  # test, build, auto version + zip + GitHub Release on push to main
├── Cargo.toml / Cargo.lock        # Rust package
├── src/main.rs                    # OpenAction actions, 60 s history, ~10 fps frame loop
├── src/stats.rs                   # /proc + hwmon + amdgpu sysfs reads
├── src/render.rs                  # animated SVG frames: sparkline, liquid, liquid history
├── tests/protocol.rs              # fake OpenDeck driving the real binary
├── build-zip.sh                   # builds the binary and packages dist/SystemMonitor.zip
├── docs/store-icon.png            # icon for the plugin catalogue
├── tools/next-version.py          # next release version from Conventional Commits
├── tools/make-icons.sh            # SVG -> PNG icons
├── tools/preview.js               # renders docs/preview.gif (all styles, simulated load spike)
├── docs/preview.gif, styles.png   # README previews
└── io.github.mspiechowicz.systemmonitor.sdPlugin/
    ├── manifest.json      # plugin definition + 5 actions (UUID io.github.mspiechowicz.systemmonitor.*)
    ├── <target>/bin/systemmonitor  # the binary (built, not in git)
    ├── pi/inspector.html  # settings panel: animation style per key
    ├── icon.svg / icon.png  # plugin icon: usage bars + pulse line (+ @2x PNG)
    └── icons/           # action/key icons (SVG + PNG, tile style)
```

## License

See [LICENSE](LICENSE).
