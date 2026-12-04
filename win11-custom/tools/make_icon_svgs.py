"""Writes the icon set (macOS style, green) as SVG files into icons-src/.
Run tools/build_icons.sh afterwards to turn them into .ico files in payload/icons/."""
from pathlib import Path

OUT = Path(__file__).resolve().parent.parent / 'icons-src'
GLYPH = '#1f6b3f'

DEFS = '''<defs>
<linearGradient id="fb" x1="0" y1="0" x2="0" y2="1"><stop offset="0" stop-color="#7fd49a"/><stop offset="1" stop-color="#3aa865"/></linearGradient>
<linearGradient id="ft" x1="0" y1="0" x2="0" y2="1"><stop offset="0" stop-color="#3fae68"/><stop offset="1" stop-color="#2a8f52"/></linearGradient>
<linearGradient id="dr" x1="0" y1="0" x2="0" y2="1"><stop offset="0" stop-color="#f2f2f4"/><stop offset="1" stop-color="#b9bac0"/></linearGradient>
</defs>'''

FOLDER = ('<path d="M4 8a4 4 0 0 1 4-4h16l5 5h27a4 4 0 0 1 4 4v4H4z" fill="url(#ft)"/>'
          '<rect x="2" y="13" width="60" height="37" rx="5" fill="url(#fb)"/>'
          '<rect x="2" y="13" width="60" height="2" rx="1" fill="#b8f0c8" opacity=".7"/>')
FOLDER_OPEN = ('<path d="M4 8a4 4 0 0 1 4-4h16l5 5h27a4 4 0 0 1 4 4v4H4z" fill="url(#ft)"/>'
               '<path d="M8 18h54a3 3 0 0 1 3 3.6L61 47a4 4 0 0 1-4 3H6a4 4 0 0 1-4-4.6L5 21a3 3 0 0 1 3-3z" fill="url(#fb)"/>')

G = {
 'desktop':   f'<rect x="22" y="24" width="20" height="13" rx="2" fill="none" stroke="{GLYPH}" stroke-width="2.4"/><path d="M28 42h8" stroke="{GLYPH}" stroke-width="2.4" stroke-linecap="round"/>',
 'documents': f'<path d="M25 21h10l5 5v16H25z" fill="none" stroke="{GLYPH}" stroke-width="2.4" stroke-linejoin="round"/><path d="M29 32h7M29 37h7" stroke="{GLYPH}" stroke-width="2"/>',
 'downloads': f'<circle cx="32" cy="32" r="10" fill="none" stroke="{GLYPH}" stroke-width="2.4"/><path d="M32 26v11M27.5 33l4.5 4.5 4.5-4.5" fill="none" stroke="{GLYPH}" stroke-width="2.4" stroke-linecap="round" stroke-linejoin="round"/>',
 'pictures':  f'<rect x="22" y="23" width="20" height="17" rx="2.5" fill="none" stroke="{GLYPH}" stroke-width="2.4"/><path d="M24 38l6-7 4 4 3-3 4 5" fill="none" stroke="{GLYPH}" stroke-width="2" stroke-linejoin="round"/>',
 'music':     f'<path d="M29 38V24l11-3v14" fill="none" stroke="{GLYPH}" stroke-width="2.4" stroke-linejoin="round"/><circle cx="26.5" cy="38.5" r="3" fill="{GLYPH}"/><circle cx="37.5" cy="35.5" r="3" fill="{GLYPH}"/>',
 'videos':    f'<rect x="21" y="23" width="22" height="17" rx="2.5" fill="none" stroke="{GLYPH}" stroke-width="2.4"/><path d="M29.5 27.5v8l6.5-4z" fill="{GLYPH}"/>',
 'games':     f'<path d="M23 27h18a4 4 0 0 1 4 4l1 6a3 3 0 0 1-5 2l-3-3H26l-3 3a3 3 0 0 1-5-2l1-6a4 4 0 0 1 4-4z" fill="none" stroke="{GLYPH}" stroke-width="2.2" stroke-linejoin="round"/><path d="M26 30v5M23.5 32.5h5" stroke="{GLYPH}" stroke-width="2"/>',
 'user':      f'<circle cx="32" cy="27" r="4.5" fill="none" stroke="{GLYPH}" stroke-width="2.4"/><path d="M23.5 42a8.5 8.5 0 0 1 17 0" fill="none" stroke="{GLYPH}" stroke-width="2.4" stroke-linecap="round"/>',
}

SYSTEM = {
 'this-pc': '<rect x="6" y="2" width="52" height="34" rx="5" fill="#2b2b2e"/><rect x="10" y="6" width="44" height="26" rx="2" fill="#3f9a63"/><path d="M26 36h12l3 10H23z" fill="url(#dr)"/><rect x="18" y="45" width="28" height="3" rx="1.5" fill="#b9bac0"/>',
 'drive': '<rect x="2" y="10" width="60" height="32" rx="7" fill="url(#dr)"/><rect x="2" y="32" width="60" height="10" rx="5" fill="#9fa0a6"/><circle cx="52" cy="37" r="2.2" fill="#3ddc84"/>',
 'drive-system': '<rect x="2" y="10" width="60" height="32" rx="7" fill="url(#dr)"/><rect x="2" y="32" width="60" height="10" rx="5" fill="#9fa0a6"/><circle cx="52" cy="37" r="2.2" fill="#3ddc84"/><path d="M10 16h5.5v5.5H10zM16.5 16H22v5.5h-5.5zM10 22.5h5.5V28H10zM16.5 22.5H22V28h-5.5z" fill="#2a8f52"/>',
 'recycle-empty': '<path d="M18 9h28l-3 39a3 3 0 0 1-3 3H24a3 3 0 0 1-3-3z" fill="#d9dadf"/><path d="M25 15l1 31M32 15v31M39 15l-1 31" stroke="#9a9ba2" stroke-width="1.6"/><rect x="15" y="4" width="34" height="6" rx="3" fill="#c4c5cb"/>',
 'recycle-full': '<path d="M20 6l8 4 6-6 8 5 3-2-3 8H20z" fill="#f2f2f4" stroke="#b9bac0"/><path d="M18 11h28l-3 37a3 3 0 0 1-3 3H24a3 3 0 0 1-3-3z" fill="#d9dadf"/><path d="M25 17l1 29M32 17v29M39 17l-1 29" stroke="#9a9ba2" stroke-width="1.6"/>',
 'network': '<circle cx="32" cy="26" r="22" fill="#4fbf7d"/><path d="M10 26h44M32 4c8 7 8 37 0 44M32 4c-8 7-8 37 0 44M14 15h36M14 37h36" fill="none" stroke="#e9fff1" stroke-width="1.6"/>',
}

FILES = {  # name: (label, colour)
 'file-pdf': ('PDF', '#d64541'), 'file-archive': ('ZIP', '#6e6e73'), 'file-image': ('JPG', '#2e9b5f'),
 'file-video': ('MP4', '#8e44c9'), 'file-audio': ('MP3', '#d2477a'), 'file-text': ('TXT', '#5a5a60'),
 'file-doc': ('DOC', '#2b6cd4'), 'file-sheet': ('XLS', '#1f8a4c'),
}


def svg(body, viewbox='0 -6 64 64'):
    return f'<svg xmlns="http://www.w3.org/2000/svg" viewBox="{viewbox}" width="256" height="256">{DEFS}{body}</svg>\n'


def main():
    OUT.mkdir(exist_ok=True)
    out = {'folder': svg(FOLDER), 'folder-open': svg(FOLDER_OPEN)}
    for k, g in G.items():
        out[f'folder-{k}'] = svg(FOLDER + g)
    for k, b in SYSTEM.items():
        out[k] = svg(b)
    for k, (label, colour) in FILES.items():
        page = ('<path d="M10 2h26l14 14v42a4 4 0 0 1-4 4H10a4 4 0 0 1-4-4V6a4 4 0 0 1 4-4z" fill="#f7f7f9" stroke="#d6d7dc"/>'
                '<path d="M36 2v10a4 4 0 0 0 4 4h10z" fill="#d6d7dc"/>'
                f'<rect x="9" y="38" width="34" height="15" rx="3" fill="{colour}"/>'
                f'<text x="26" y="49.5" text-anchor="middle" font-size="10.5" font-weight="700" fill="#fff" font-family="Segoe UI,Arial,sans-serif">{label}</text>')
        out[k] = svg(page, '-4 0 64 64')
    for name, text in out.items():
        (OUT / f'{name}.svg').write_text(text, encoding='utf-8')
    print(f'{len(out)} SVG files in {OUT}')


if __name__ == '__main__':
    main()
