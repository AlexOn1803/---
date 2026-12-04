"""Wallpaper of the "macOS Green" theme: aurora over mountains and a lake, dark and light, as SVG (16:9).
Writes wallpapers-src/aurora-<mode>.svg; tools/build_wallpapers.sh renders them to 4K JPG in payload/theme/."""
import math
import random
from pathlib import Path

OUT = Path(__file__).resolve().parent.parent / 'wallpapers-src'
W, H = 1600, 900


def grad(id_, stops, vertical=True):
    x2, y2 = ('0', '1') if vertical else ('1', '0')
    s = ''.join(f'<stop offset="{o}" stop-color="{c}" stop-opacity="{a}"></stop>' for o, c, a in stops)
    return f'<linearGradient id="{id_}" x1="0" y1="0" x2="{x2}" y2="{y2}">{s}</linearGradient>'


def grain_defs(u, strength):
    return (f'<filter id="{u}gr" x="0" y="0" width="100%" height="100%"><feTurbulence type="fractalNoise" baseFrequency="0.85" numOctaves="2" seed="3" stitchTiles="stitch"></feTurbulence>'
            f'<feColorMatrix type="saturate" values="0"></feColorMatrix><feComponentTransfer><feFuncA type="table" tableValues="0 {strength}"></feFuncA></feComponentTransfer></filter>')


def grain(u):
    return f'<rect width="{W}" height="{H}" filter="url(#{u}gr)" opacity=".9"></rect>'


def stars(rnd, n, ymax, color='#e9fff1'):
    out = ''
    for _ in range(n):
        r = rnd.choice((0.6, 0.8, 0.8, 1.0, 1.2, 1.6))
        out += f'<circle cx="{rnd.uniform(0, W):.0f}" cy="{rnd.uniform(0, ymax):.0f}" r="{r}" fill="{color}" opacity="{rnd.uniform(.25, .95):.2f}"></circle>'
    for _ in range(6):  # a few bright stars with a soft cross glow
        x, y = rnd.uniform(0, W), rnd.uniform(0, ymax * .8)
        out += (f'<circle cx="{x:.0f}" cy="{y:.0f}" r="5" fill="{color}" opacity=".18"></circle><circle cx="{x:.0f}" cy="{y:.0f}" r="1.8" fill="#fff"></circle>'
                f'<path d="M{x - 9:.0f} {y:.0f}h18M{x:.0f} {y - 9:.0f}v18" stroke="#fff" stroke-width=".6" opacity=".6"></path>')
    return out


def ridge(base, amp, seed, step=8, jag=0.0):
    rnd = random.Random(seed)
    ph = [rnd.uniform(0, 6.28) for _ in range(4)]
    pts = []
    for x in range(0, W + step, step):
        y = (base + amp * math.sin(x / 260 + ph[0]) + amp * .45 * math.sin(x / 117 + ph[1])
             + amp * .2 * math.sin(x / 53 + ph[2]))
        if jag:
            y += rnd.uniform(-jag, jag)
        pts.append((x, y))
    return pts


def path_from(pts, close=True):
    d = 'M' + ' L'.join(f'{x:.0f} {y:.1f}' for x, y in pts)
    return d + (f' L{W} {H} L0 {H} Z' if close else '')


def pine(x, y, h, color):
    w = h * .42
    return (f'<path d="M{x:.1f} {y - h:.1f} L{x + w * .55:.1f} {y - h * .45:.1f} L{x + w * .3:.1f} {y - h * .45:.1f} '
            f'L{x + w * .75:.1f} {y:.1f} L{x - w * .75:.1f} {y:.1f} L{x - w * .3:.1f} {y - h * .45:.1f} L{x - w * .55:.1f} {y - h * .45:.1f} Z" fill="{color}"></path>')


# ----------------------------------------------------------------------------- 1. aurora over mountains and a lake
def aurora(m, u):
    dark = m == 'dark'
    rnd = random.Random(11)
    sky = [(0, '#030b08', 1), (.55, '#08241a', 1), (1, '#0f3a2a', 1)] if dark else [(0, '#f3fbf6', 1), (.6, '#dff3e8', 1), (1, '#c9ecd9', 1)]
    defs = grad(f'{u}sky', sky) + grain_defs(u, .07 if dark else .05)
    defs += (f'<filter id="{u}wave" x="-30%" y="-40%" width="160%" height="180%"><feTurbulence type="fractalNoise" baseFrequency="0.002 0.009" numOctaves="2" seed="5"></feTurbulence>'
             f'<feDisplacementMap in="SourceGraphic" scale="70"></feDisplacementMap><feGaussianBlur stdDeviation="12"></feGaussianBlur></filter>')
    defs += f'<filter id="{u}soft" x="-100%" y="-400%" width="300%" height="900%"><feGaussianBlur stdDeviation="40"></feGaussianBlur></filter><filter id="{u}refl" x="-10%" y="-10%" width="120%" height="120%"><feGaussianBlur stdDeviation="5 14"></feGaussianBlur></filter>'
    curtain_cols = ['#39d98a', '#2fbf8f', '#7fe0b0', '#1fa37a'] if dark else ['#5fc690', '#7fd3b8', '#9fe0c0', '#4fb88a']
    aur = ''
    for i, (x0, w, c) in enumerate([(120, 520, curtain_cols[0]), (520, 640, curtain_cols[1]), (980, 480, curtain_cols[2]), (1250, 420, curtain_cols[3])]):
        defs += grad(f'{u}c{i}', [(0, c, 0), (.35, c, .75 if dark else .55), (.8, c, .25), (1, c, 0)])
        aur += f'<path d="M{x0} 520 C {x0 + w * .3} 300 {x0 + w * .6} 380 {x0 + w} 120 L {x0 + w} 60 C {x0 + w * .6} 300 {x0 + w * .3} 220 {x0} 440 Z" fill="url(#{u}c{i})"></path>'
        for k in range(14):  # vertical rays inside each curtain
            xx = x0 + w * k / 14 + rnd.uniform(-8, 8)
            aur += f'<rect x="{xx:.0f}" y="{rnd.uniform(90, 260):.0f}" width="{rnd.uniform(4, 12):.1f}" height="{rnd.uniform(160, 330):.0f}" fill="url(#{u}c{i})" opacity=".55"></rect>'
    body = f'<rect width="{W}" height="{H}" fill="url(#{u}sky)"></rect>'
    if dark:
        body += stars(rnd, 230, 560)
    else:
        body += f'<g filter="url(#{u}soft)" opacity=".7"><ellipse cx="300" cy="140" rx="260" ry="50" fill="#fff"></ellipse><ellipse cx="1200" cy="200" rx="320" ry="60" fill="#fff"></ellipse></g>'
    body += f'<g filter="url(#{u}wave)">{aur}</g>'
    # mountains: far, mid, near
    mcols = ['#0e3326', '#0b281e', '#071a13'] if dark else ['#a9dcc0', '#86c9a5', '#5fae86']
    horizon = 640
    far = ridge(520, 40, 1, step=6, jag=6)
    mid = ridge(570, 34, 2, step=6, jag=5)
    near = ridge(612, 20, 3, step=6, jag=4)
    for pts, c in ((far, mcols[0]), (mid, mcols[1]), (near, mcols[2])):
        pts = [(x, min(y, horizon)) for x, y in pts]
        body += f'<path d="{path_from(pts)}" fill="{c}"></path>'
    # forest line on the near ridge
    for x, y in near[::2]:
        if rnd.random() < .8 and y < horizon - 4:
            body += pine(x + rnd.uniform(-3, 3), min(y + 3, horizon), rnd.uniform(14, 30), mcols[2])
    # lake with a mirrored, blurred reflection
    lake = '#061611' if dark else '#bfe6d2'
    body += f'<rect x="0" y="{horizon}" width="{W}" height="{H - horizon}" fill="{lake}"></rect>'
    body += (f'<g opacity="{.45 if dark else .35}" filter="url(#{u}refl)" transform="translate(0 {horizon * 2}) scale(1 -1)">'
             f'<g filter="url(#{u}wave)">{aur}</g><path d="{path_from([(x, min(y, horizon)) for x, y in near], close=False)} L{W} {horizon} L0 {horizon} Z" fill="{mcols[2]}"></path></g>')
    for _ in range(40):  # ripples
        y = rnd.uniform(horizon + 8, H - 10)
        x = rnd.uniform(0, W)
        body += f'<rect x="{x:.0f}" y="{y:.0f}" width="{rnd.uniform(30, 160):.0f}" height="1.2" fill="{"#7fe0b0" if dark else "#ffffff"}" opacity="{rnd.uniform(.08, .3):.2f}"></rect>'
    return defs, body + grain(u)


CONCEPTS = {'aurora': aurora}


def main():
    OUT.mkdir(exist_ok=True)
    for name, fn in CONCEPTS.items():
        for mode in ('dark', 'light'):
            defs, body = fn(mode, f'{name[0]}{mode[0]}')
            svg = (f'<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 {W} {H}" preserveAspectRatio="xMidYMid slice" '
                   f'width="{W}" height="{H}"><defs>{defs}</defs>{body}</svg>\n')
            (OUT / f'{name}-{mode}.svg').write_text(svg, encoding='utf-8')
    print(f'{len(CONCEPTS) * 2} SVG files in {OUT}')


if __name__ == '__main__':
    main()
