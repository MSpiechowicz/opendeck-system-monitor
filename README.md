# opendeck-system-monitor

**SystemMonitor** — plugin do [OpenDeck](https://github.com/nekename/OpenDeck) pokazujący na żywo statystyki systemu na klawiszach Stream Decka. Linux, zero zależności (sam Node.js ≥ 22, czyta tylko `/proc` + sysfs).

## Co pokazuje

Każda akcja to osobny kafelek z kolorem akcentu, dużą wartością, opisem i paskiem wykorzystania:

| Akcja | Kafel | Pokazuje |
|---|---|---|
| CPU Usage | `3%` / `CPU load` (cyan) | obciążenie CPU |
| RAM Usage | `12.8` / `21% of 62 GB` (zielony) | użyty RAM w GB + % |
| GPU Usage | `8%` / `GPU load` (pomarańczowy) | obciążenie GPU (amdgpu) |
| CPU Temp | `33°C` / `CPU temp` (bursztyn) | temperatura CPU (hwmon: k10temp/coretemp/…) |
| GPU Temp | `56°C` / `GPU temp` (czerwony) | temperatura GPU edge (amdgpu) |

Pasek zmienia kolor: zielony < 60, bursztyn < 85, czerwony ≥ 85 (% lub °C). Temperatura bez czujnika pokazuje `--°C`, GPU bez amdgpu pokazuje samo `--%`.

## Wymagania

- Linux + OpenDeck ≥ 6.0
- Node.js ≥ 22 w systemie (wbudowany klient WebSocket; ścieżkę można nadpisać zmienną `SYSSTATS_NODE`)
- opcjonalnie: sterownik `amdgpu` (GPU load/temp) i czujnik CPU w `hwmon`/`thermal` (CPU temp)

## Instalacja

```bash
# 1. Sklonuj repo i podlinkuj plugin do katalogu pluginów OpenDeck
 git clone https://github.com/MSpiechowicz/opendeck-system-monitor.git
cd opendeck-system-monitor
ln -s "$PWD/local.frogius.sysstats.sdPlugin" ~/.config/opendeck/plugins/

# (zamiast linku możesz też skopiować folder:
#  cp -r local.frogius.sysstats.sdPlugin ~/.config/opendeck/plugins/ )

# 2. Zrestartuj OpenDeck
pkill -x opendeck || true
setsid opendeck >/dev/null 2>&1 &
```

> Nazwa folderu `local.frogius.sysstats.sdPlugin` to UUID pluginu — OpenDeck wymaga, żeby nazwa katalogu zgadzała się z UUID z `manifest.json`, dlatego mimo nazwy „SystemMonitor” folder zostaje nazwany jak UUID.

3. W OpenDeck dodaj na klawisze akcje z kategorii **System Monitor** (CPU Usage, RAM Usage, GPU Usage, CPU Temp, GPU Temp) — kafelki odświeżają się co 1 s.

## Jak to działa

`run.sh` uruchamia `plugin.js` (Node, bez żadnych `npm install`), a ten łączy się WebSocketem z lokalnym portem OpenDecka (protokół Stream Deck SDK v2) i co sekundę wysyła obraz kafelka jako SVG (`setImage`) + tytuł w panelu (`setTitle`, target „software”, żeby nie nachodził na obrazek na klawiszu fizycznym).

## Struktura repo

```
local.frogius.sysstats.sdPlugin/
├── manifest.json      # definicja pluginu + 5 akcji (UUID local.frogius.sysstats.*)
├── run.sh           # launcher: znajduje Node ≥ 22 i czyści env AppImage/Flatpak
├── plugin.js        # cała logika: odczyt /proc + sysfs, render SVG, protokół SDK v2
├── icon.svg         # ikona pluginu (kaferek z 3 słupkami CPU/RAM/GPU)
└── icons/           # ikony akcji i stanów klawiszy (SVG, styl kafelka)
```

## Licencja

Zobacz [LICENSE](LICENSE).
