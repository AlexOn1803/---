#!/usr/bin/env bash
# Regenerates payload/icons/*.ico from the icon definitions. Needs Python 3 + Pillow and Node + Playwright.
set -euo pipefail
cd "$(dirname "$0")/.."
tmp=$(mktemp -d)
python3 tools/make_icon_svgs.py
node tools/render_icons.js icons-src "$tmp"
python3 tools/pack_icons.py "$tmp" payload/icons
rm -rf "$tmp"
