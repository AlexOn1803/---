"""Wallpaper concepts for the "macOS Green" theme, dark and light, as detailed SVG (16:9).
Writes wallpapers-src/<concept>-<mode>.svg."""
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


# ----------------------------------------------------------------------------- 2. hills with forest and mist
def hills(m, u):
    dark = m == 'dark'
    rnd = random.Random(21)
    sky = [(0, '#020806', 1), (.6, '#0b2219', 1), (1, '#16402d', 1)] if dark else [(0, '#e8f6fb', 1), (.6, '#eef9f1', 1), (1, '#d6f0e0', 1)]
    defs = grad(f'{u}sky', sky) + grain_defs(u, .07 if dark else .05)
    defs += f'<filter id="{u}blur" x="-100%" y="-400%" width="300%" height="900%"><feGaussianBlur stdDeviation="22"></feGaussianBlur></filter><filter id="{u}glow" x="-100%" y="-400%" width="300%" height="900%"><feGaussianBlur stdDeviation="30"></feGaussianBlur></filter>'
    body = f'<rect width="{W}" height="{H}" fill="url(#{u}sky)"></rect>'
    if dark:
        body += f'<ellipse cx="760" cy="250" rx="900" ry="70" transform="rotate(-18 760 250)" fill="#5fae86" opacity=".10" filter="url(#{u}glow)"></ellipse>'
        body += stars(rnd, 260, 480)
        body += (f'<circle cx="1180" cy="200" r="140" fill="#d9f5e3" opacity=".12" filter="url(#{u}glow)"></circle>'
                 f'<circle cx="1180" cy="200" r="58" fill="#e8fbef"></circle>'
                 f'<circle cx="1162" cy="186" r="9" fill="#c9e8d5"></circle><circle cx="1198" cy="214" r="13" fill="#cfeadb"></circle><circle cx="1186" cy="176" r="5" fill="#c9e8d5"></circle>')
    else:
        body += (f'<circle cx="1180" cy="230" r="230" fill="#fffbe6" opacity=".55" filter="url(#{u}glow)"></circle><circle cx="1180" cy="230" r="70" fill="#fffdf2"></circle>')
        body += f'<g filter="url(#{u}blur)" opacity=".85"><ellipse cx="320" cy="170" rx="210" ry="38" fill="#fff"></ellipse><ellipse cx="440" cy="150" rx="140" ry="34" fill="#fff"></ellipse><ellipse cx="860" cy="110" rx="180" ry="28" fill="#fff"></ellipse></g>'
        for _ in range(7):  # birds
            x, y, s = rnd.uniform(500, 1000), rnd.uniform(160, 300), rnd.uniform(5, 9)
            body += f'<path d="M{x - s:.0f} {y:.0f} q{s / 2:.1f} -{s / 2:.1f} {s:.1f} 0 q{s / 2:.1f} -{s / 2:.1f} {s:.1f} 0" fill="none" stroke="#2f6b4a" stroke-width="1.4"></path>'
    layers = (['#0f3527', '#11402c', '#14532d', '#186638', '#1e8449', '#25985a', '#2fa866'] if dark
              else ['#cdebd9', '#b4e2c7', '#97d6b0', '#79c697', '#5cb47f', '#41a068', '#2f8f57'])
    for i, c in enumerate(layers):
        base = 420 + i * 62
        pts = ridge(base, 34 - i * 2, 100 + i)
        body += f'<path d="{path_from(pts)}" fill="{c}"></path>'
        if i in (1, 3, 5):  # forest on some ridges, darker than the hill
            tc = layers[min(i + 1, len(layers) - 1)] if not dark else layers[max(i - 1, 0)]
            for x, y in pts[::2]:
                if rnd.random() < .55:
                    body += pine(x + rnd.uniform(-3, 3), y + 4, rnd.uniform(10, 18) * (1 + i * .25), tc)
        if i < len(layers) - 1:  # mist between layers
            body += f'<rect x="-50" y="{base + 18}" width="{W + 100}" height="26" fill="{"#9fdcbc" if dark else "#ffffff"}" opacity="{.10 if dark else .5}" filter="url(#{u}blur)"></rect>'
    if dark:  # fireflies in the foreground
        for _ in range(30):
            x, y = rnd.uniform(0, W), rnd.uniform(760, 890)
            body += f'<circle cx="{x:.0f}" cy="{y:.0f}" r="3.5" fill="#c8ffb0" opacity=".2"></circle><circle cx="{x:.0f}" cy="{y:.0f}" r="1.2" fill="#eaffd8"></circle>'
    return defs, body + grain(u)


# ----------------------------------------------------------------------------- 3. rings with highlights and planets
def rings(m, u):
    dark = m == 'dark'
    rnd = random.Random(31)
    base = '#08160f' if dark else '#f1f9f4'
    cols = (['#0d2a1e', '#103524', '#14462d', '#175a36', '#1d7343', '#26905a', '#3dab73', '#7fd49a'] if dark
            else ['#e2f3e9', '#cdebd9', '#b6e2c8', '#9ad6b3', '#7cc89b', '#5db783', '#3fa26a', '#2a8a55'])
    defs = grain_defs(u, .06 if dark else .045)
    defs += f'<filter id="{u}s" x="-20%" y="-20%" width="140%" height="140%"><feDropShadow dx="-10" dy="-10" stdDeviation="18" flood-color="#000" flood-opacity="{.45 if dark else .14}"></feDropShadow></filter>'
    body = f'<rect width="{W}" height="{H}" fill="{base}"></rect>'
    # faint dot grid in the background
    for gx in range(40, W, 40):
        for gy in range(40, H, 40):
            if gx + gy < 1500:
                body += f'<circle cx="{gx}" cy="{gy}" r="1" fill="{"#2fa866" if dark else "#3fa26a"}" opacity="{.18 if dark else .2}"></circle>'
    cx, cy = 1420, 1020
    for i, c in enumerate(cols):
        r = 1300 - i * 140
        defs += f'<radialGradient id="{u}r{i}" cx="{cx}" cy="{cy}" r="{r}" gradientUnits="userSpaceOnUse"><stop offset=".7" stop-color="{c}"></stop><stop offset="1" stop-color="{cols[min(i + 1, len(cols) - 1)]}"></stop></radialGradient>'
        body += f'<circle cx="{cx}" cy="{cy}" r="{r}" fill="url(#{u}r{i})" filter="url(#{u}s)"></circle>'
        body += f'<circle cx="{cx}" cy="{cy}" r="{r - 3}" fill="none" stroke="#ffffff" stroke-width="1.2" opacity="{.10 if dark else .45}"></circle>'
        if i % 2 == 1:  # dotted orbit inside every other ring
            body += f'<circle cx="{cx}" cy="{cy}" r="{r - 70}" fill="none" stroke="#ffffff" stroke-width="2" stroke-dasharray="1 14" stroke-linecap="round" opacity="{.25 if dark else .5}"></circle>'
    # small planets on the orbits
    for r, ang, pr in ((1160, 200, 16), (880, 222, 11), (600, 190, 22), (460, 238, 8)):
        a = math.radians(ang)
        px, py = cx + (r - 70) * math.cos(a), cy + (r - 70) * math.sin(a)
        if 0 < px < W and 0 < py < H:
            defs += f'<radialGradient id="{u}p{r}" cx=".35" cy=".35"><stop offset="0" stop-color="#ffffff"></stop><stop offset="1" stop-color="{"#7fd49a" if dark else "#3fa26a"}"></stop></radialGradient>'
            body += f'<circle cx="{px:.0f}" cy="{py:.0f}" r="{pr}" fill="url(#{u}p{r})" filter="url(#{u}s)"></circle>'
    if dark:
        body += stars(rnd, 70, 500)
    return defs, body + grain(u)


# ----------------------------------------------------------------------------- 4. waves with highlights and particles
def waves(m, u):
    dark = m == 'dark'
    rnd = random.Random(41)
    sky = [(0, '#030b08', 1), (1, '#0d2e21', 1)] if dark else [(0, '#f5fcf7', 1), (1, '#dcf2e5', 1)]
    defs = grad(f'{u}bg', sky) + grain_defs(u, .07 if dark else .05)
    defs += f'<filter id="{u}sh" x="-5%" y="-20%" width="110%" height="140%"><feDropShadow dx="0" dy="-8" stdDeviation="16" flood-color="#000" flood-opacity="{.42 if dark else .13}"></feDropShadow></filter>'
    defs += f'<filter id="{u}bk" x="-100%" y="-100%" width="300%" height="300%"><feGaussianBlur stdDeviation="3"></feGaussianBlur></filter>'
    body = f'<rect width="{W}" height="{H}" fill="url(#{u}bg)"></rect>'
    for _ in range(26):  # bokeh particles in the sky
        r = rnd.uniform(3, 16)
        body += f'<circle cx="{rnd.uniform(0, W):.0f}" cy="{rnd.uniform(0, 420):.0f}" r="{r:.1f}" fill="{"#7fd49a" if dark else "#3fa26a"}" opacity="{rnd.uniform(.08, .3):.2f}" filter="url(#{u}bk)"></circle>'
    shades = (['#103a2c', '#124530', '#14532d', '#176638', '#1b7841', '#1e8449', '#27985a', '#2fa866', '#58c083', '#7fd49a'] if dark
              else ['#d8f0e2', '#c8eada', '#b6e2c8', '#a4dbbb', '#8fd2aa', '#79c697', '#63b985', '#4fab75', '#3d9c66', '#2f8f57'])
    for i, c in enumerate(shades):
        top = -80 + i * 78
        c2 = shades[min(i + 2, len(shades) - 1)]
        defs += grad(f'{u}w{i}', [(0, c, 1), (1, c2, 1)], vertical=False)
        d = f'M0 {top + 300} C 420 {top - 60 + i * 6} 860 {top + 380} {W} {top - 200 + i * 10}'
        body += f'<path d="{d} L {W} {H} L 0 {H} Z" fill="url(#{u}w{i})" filter="url(#{u}sh)"></path>'
        body += f'<path d="{d}" fill="none" stroke="#ffffff" stroke-width="{2.2 if i % 2 else 1.2}" opacity="{.12 if dark else .5}"></path>'
        if i % 3 == 2:  # sparkle line along some crests
            body += f'<path d="{d}" fill="none" stroke="#ffffff" stroke-width="2.4" stroke-dasharray="0.1 22" stroke-linecap="round" opacity="{.35 if dark else .7}" transform="translate(0 10)"></path>'
    return defs, body + grain(u)


CONCEPTS = {'aurora': aurora, 'hills': hills, 'rings': rings, 'waves': waves}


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
