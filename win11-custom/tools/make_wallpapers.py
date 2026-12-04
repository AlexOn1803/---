"""Wallpaper concepts for the "macOS Green" theme, dark and light, as SVG (16:9).
Writes wallpapers-src/<concept>-<mode>.svg. tools/build_wallpapers.sh renders the chosen one to JPG."""
import random
from pathlib import Path

OUT = Path(__file__).resolve().parent.parent / 'wallpapers-src'
W, H = 1600, 900

PAL = {
    'dark':  dict(base='#0a1d15', deep='#0f2a20', g1='#14532d', g2='#1e8449', g3='#2fa866', g4='#7fd49a', teal='#1f6f6a', sky1='#06120d', sky2='#123528', orb='#d9f5e3'),
    'light': dict(base='#eef8f1', deep='#d7efe0', g1='#bfe8cf', g2='#8fd9ae', g3='#5fb889', g4='#2f9e63', teal='#86cfc6', sky1='#f4fbf6', sky2='#cdeedb', orb='#ffffff'),
}


def grad(id_, c1, c2, vertical=True):
    x2, y2 = ('0', '1') if vertical else ('1', '0')
    return (f'<linearGradient id="{id_}" x1="0" y1="0" x2="{x2}" y2="{y2}">'
            f'<stop offset="0" stop-color="{c1}"></stop><stop offset="1" stop-color="{c2}"></stop></linearGradient>')


def wrap(defs, body, uid):
    return (f'<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 {W} {H}" preserveAspectRatio="xMidYMid slice" '
            f'width="{W}" height="{H}"><defs>{defs}</defs>{body}</svg>\n')


def waves(m, p, u):
    defs = grad(f'{u}bg', p['sky1'], p['sky2'])
    defs += f'<filter id="{u}sh" x="-5%" y="-20%" width="110%" height="140%"><feDropShadow dx="0" dy="-6" stdDeviation="14" flood-color="#000" flood-opacity="{0.35 if m == "dark" else 0.12}"></feDropShadow></filter>'
    layers = [(p['teal'], p['g1'], 300), (p['g1'], p['g2'], 420), (p['g2'], p['g3'], 540), (p['g3'], p['g4'], 660), (p['g4'], p['g3'], 780)]
    if m == 'light':
        layers = [(p['g1'], p['teal'], 300), (p['g2'], p['g1'], 420), (p['g3'], p['g2'], 540), (p['g4'], p['g3'], 660), (p['g3'], p['g4'], 780)]
    body = f'<rect width="{W}" height="{H}" fill="url(#{u}bg)"></rect>'
    for i, (c1, c2, y) in enumerate(layers):
        defs += grad(f'{u}w{i}', c1, c2, vertical=False)
        # big diagonal sweeps rising to the right
        top = y - 200
        body += (f'<path d="M0 {top + 260} C 420 {top - 120} 860 {top + 330} {W} {top - 260} '
                 f'L {W} {H} L 0 {H} Z" fill="url(#{u}w{i})" filter="url(#{u}sh)"></path>')
    return wrap(defs, body, u)


def aurora(m, p, u):
    defs = f'<filter id="{u}b" x="-50%" y="-50%" width="200%" height="200%"><feGaussianBlur stdDeviation="110"></feGaussianBlur></filter>'
    body = f'<rect width="{W}" height="{H}" fill="{p["base"]}"></rect><g filter="url(#{u}b)">'
    blobs = [(260, 180, 420, 260, p['g2']), (1250, 220, 460, 300, p['teal']), (820, 760, 620, 260, p['g3']), (1450, 820, 300, 220, p['g4']), (120, 820, 320, 200, p['g1'])]
    for cx, cy, rx, ry, c in blobs:
        body += f'<ellipse cx="{cx}" cy="{cy}" rx="{rx}" ry="{ry}" fill="{c}" opacity="{0.9 if m == "dark" else 0.8}"></ellipse>'
    body += '</g>'
    return wrap(defs, body, u)


def hills(m, p, u):
    defs = grad(f'{u}sky', p['sky1'], p['sky2'])
    body = f'<rect width="{W}" height="{H}" fill="url(#{u}sky)"></rect>'
    if m == 'dark':
        rnd = random.Random(7)
        for _ in range(90):
            body += f'<circle cx="{rnd.randint(0, W)}" cy="{rnd.randint(0, 430)}" r="{rnd.choice((0.8, 1.1, 1.5))}" fill="#e9fff1" opacity="{rnd.choice((.35, .55, .8))}"></circle>'
        body += f'<circle cx="1180" cy="230" r="70" fill="{p["orb"]}" opacity=".92"></circle><circle cx="1210" cy="212" r="64" fill="{p["sky1"]}" opacity=".9"></circle>'
    else:
        defs += f'<radialGradient id="{u}sun"><stop offset="0" stop-color="#ffffff"></stop><stop offset="1" stop-color="#ffffff" stop-opacity="0"></stop></radialGradient>'
        body += f'<circle cx="1180" cy="240" r="260" fill="url(#{u}sun)"></circle><circle cx="1180" cy="240" r="80" fill="#fffdf3"></circle>'
    hills_ = [(p['teal'], 520, 120), (p['g1'], 600, 90), (p['g2'], 680, 110), (p['g3'], 760, 80), (p['g4'] if m == 'dark' else p['g4'], 830, 60)]
    if m == 'dark':
        hills_ = [('#123d35', 520, 120), ('#14532d', 600, 90), ('#1a6b3d', 680, 110), ('#1e8449', 760, 80), ('#2fa866', 830, 60)]
    for c, y, a in hills_:
        body += (f'<path d="M0 {y} Q 250 {y - a} 520 {y - a * .2} T 1060 {y - a * .5} T {W} {y - a * .1} L {W} {H} L 0 {H} Z" fill="{c}"></path>')
    return wrap(defs, body, u)


def rings(m, p, u):
    body = f'<rect width="{W}" height="{H}" fill="{p["base"]}"></rect>'
    cols = ([p['deep'], '#113b29', p['g1'], '#19703f', p['g2'], p['g3'], p['g4']] if m == 'dark'
            else [p['deep'], p['g1'], '#a7e0be', p['g2'], '#77c99b', p['g3'], p['g4']])
    defs = f'<filter id="{u}s"><feDropShadow dx="-8" dy="-8" stdDeviation="16" flood-color="#000" flood-opacity="{0.4 if m == "dark" else 0.12}"></feDropShadow></filter>'
    for i, c in enumerate(cols):
        r = 1250 - i * 150
        body += f'<circle cx="1420" cy="1020" r="{r}" fill="{c}" filter="url(#{u}s)"></circle>'
    return wrap(defs, body, u)


CONCEPTS = {'waves': waves, 'aurora': aurora, 'hills': hills, 'rings': rings}


def main():
    OUT.mkdir(exist_ok=True)
    for name, fn in CONCEPTS.items():
        for mode in ('dark', 'light'):
            (OUT / f'{name}-{mode}.svg').write_text(fn(mode, PAL[mode], f'{name[0]}{mode[0]}'), encoding='utf-8')
    print(f'{len(CONCEPTS) * 2} SVG files in {OUT}')


if __name__ == '__main__':
    main()
