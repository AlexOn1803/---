#!/usr/bin/env bash
# Regenerates payload/theme/wallpaper-{dark,light}.jpg (3840x2160). Needs Python 3 and Node + Playwright.
set -euo pipefail
cd "$(dirname "$0")/.."
python3 tools/make_wallpapers.py
node tools/render_wallpapers.js wallpapers-src payload/theme
