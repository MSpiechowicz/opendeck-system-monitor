#!/bin/sh
# Packages the plugin into dist/SystemMonitor-v<version>.zip, ready for
# OpenDeck: Plugins -> Install from file (the zip must contain the .sdPlugin
# folder at its root — that is what OpenDeck's zip_extract looks for).
set -e
cd "$(dirname "$0")"
VER="$(python3 -c "import json; print(json.load(open('local.frogius.sysstats.sdPlugin/manifest.json'))['Version'])")"
OUT="dist/SystemMonitor-v$VER.zip"
mkdir -p dist
python3 - "$OUT" << 'EOF'
import os, sys, zipfile
out = sys.argv[1]
src = "local.frogius.sysstats.sdPlugin"
with zipfile.ZipFile(out, "w", zipfile.ZIP_DEFLATED) as z:
    for root, dirs, files in os.walk(src):
        for name in dirs:
            zi = zipfile.ZipInfo(os.path.join(root, name) + "/", date_time=(2026, 1, 1, 0, 0, 0))
            zi.external_attr = (0o755 << 16) | 0x10  # unix dir + MS-DOS dir bit
            z.writestr(zi, b"")
        for name in files:
            p = os.path.join(root, name)
            zi = zipfile.ZipInfo(p, date_time=(2026, 1, 1, 0, 0, 0))
            zi.external_attr = (0o755 if os.access(p, os.X_OK) else 0o644) << 16
            zi.compress_type = zipfile.ZIP_DEFLATED
            with open(p, "rb") as fh:
                z.writestr(zi, fh.read())
print("wrote", out)
EOF
unzip -l "$OUT"
