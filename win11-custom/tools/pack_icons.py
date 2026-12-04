"""Packs PNGs (256 px) into multi-size .ico files: 16, 20, 24, 32, 40, 48, 64, 96, 128, 256.
Usage: python3 tools/pack_icons.py <png dir> <ico out dir>"""
import sys
from pathlib import Path
from PIL import Image

SIZES = [(s, s) for s in (16, 20, 24, 32, 40, 48, 64, 96, 128, 256)]

src, out = Path(sys.argv[1]), Path(sys.argv[2])
out.mkdir(parents=True, exist_ok=True)
for png in sorted(src.glob('*.png')):
    Image.open(png).convert('RGBA').save(out / (png.stem + '.ico'), sizes=SIZES)
# blank.ico: fully transparent, replaces the shortcut arrow overlay
Image.new('RGBA', (256, 256), (0, 0, 0, 0)).save(out / 'blank.ico', sizes=[(16, 16), (32, 32), (48, 48), (256, 256)])
print(f'{len(list(out.glob("*.ico")))} .ico files in {out}')
