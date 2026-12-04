"""Synthesises the "macOS Green" sound scheme: short, soft, original sounds (no samples from anywhere).
Writes payload/sounds/*.wav (44.1 kHz, 16-bit, mono)."""
from pathlib import Path
import wave

import numpy as np

OUT = Path(__file__).resolve().parent.parent / 'payload' / 'sounds'
SR = 44100
RNG = np.random.default_rng(7)


def t(dur):
    return np.arange(int(SR * dur)) / SR


def env(n, attack=0.004, decay=6.0):
    x = np.arange(n) / SR
    a = np.clip(x / attack, 0, 1)
    return a * np.exp(-decay * x)


def bell(freq, dur, decay=6.0, partials=((1, 1), (2.01, .35), (3.02, .12), (4.2, .05))):
    x = t(dur)
    s = sum(a * np.sin(2 * np.pi * freq * k * x) * np.exp(-decay * k ** .5 * x) for k, a in partials)
    return s * env(len(x), decay=0)


def soft(freq, dur, decay=8.0, glide=0.0):
    x = t(dur)
    f = freq * (1 + glide * x / dur)
    phase = 2 * np.pi * np.cumsum(f) / SR
    s = np.sin(phase) + .25 * np.sin(2 * phase) + .08 * np.sin(3 * phase)
    return s * env(len(x), decay=decay)


def seq(*parts, gap=0.0):
    """Notes one after another; each part is (offset seconds, signal)."""
    end = max(off + len(sig) / SR for off, sig in parts) + gap
    out = np.zeros(int(SR * end) + 1)
    for off, sig in parts:
        i = int(SR * off)
        out[i:i + len(sig)] += sig
    return out


def reverb(sig, amount=.18):
    out = sig.copy()
    for d, g in ((0.031, .5), (0.047, .4), (0.071, .3), (0.113, .2)):
        k = int(SR * d)
        out[k:] += amount * g * sig[:-k]
    return out


def save(name, sig, peak=0.42):
    sig = reverb(sig)
    fade = int(SR * 0.01)
    sig[-fade:] *= np.linspace(1, 0, fade)
    sig = sig / (np.max(np.abs(sig)) or 1) * peak
    data = (sig * 32767).astype('<i2').tobytes()
    with wave.open(str(OUT / f'{name}.wav'), 'wb') as w:
        w.setnchannels(1)
        w.setsampwidth(2)
        w.setframerate(SR)
        w.writeframes(data)


def crumple(dur=0.45):
    n = int(SR * dur)
    noise = RNG.normal(0, 1, n)
    # band-limit with a simple moving average and add a few crackles
    k = 9
    noise = np.convolve(noise, np.ones(k) / k, mode='same') - np.convolve(noise, np.ones(80) / 80, mode='same')
    grains = np.zeros(n)
    for _ in range(26):
        i = RNG.integers(0, n - 400)
        grains[i:i + 400] += RNG.normal(0, 1, 400) * np.exp(-np.arange(400) / 60)
    return (noise * .6 + grains * .5) * env(n, attack=.01, decay=7)


def main():
    OUT.mkdir(parents=True, exist_ok=True)
    E5, G5, B5, C6, D6, E6, G6, B6 = 659.25, 783.99, 987.77, 1046.5, 1174.66, 1318.51, 1567.98, 1975.53
    sounds = {
        'default':        soft(880, .16, decay=26, glide=-.12),                                  # "pop"
        'notification':   seq((0, bell(E6, .9, 5)), (.09, bell(B6, .9, 5) * .8)),                # two-tone chime
        'info':           bell(G6, .45, 9),                                                      # short "tink"
        'warning':        seq((0, soft(B5, .22, 12)), (.12, soft(G5, .35, 9))),                  # falling two notes
        'error':          seq((0, soft(196, .45, 7) + .3 * soft(392, .45, 9))),                  # low "basso"
        'logon':          seq((0, bell(C6 / 2, 1.0, 3.5)), (.12, bell(E5, 1.0, 3.5)), (.24, bell(G5, 1.1, 3.2)), (.36, bell(C6, 1.3, 3))),
        'unlock':         seq((0, bell(G5, .6, 6)), (.08, bell(C6, .7, 5))),
        'logoff':         seq((0, bell(C6, .7, 5)), (.1, bell(G5, .8, 4.5))),
        'device-connect': seq((0, soft(E5 * 1.5 / 1.5, .18, 14)), (.1, soft(B5, .25, 10))),
        'device-disconnect': seq((0, soft(B5, .18, 14)), (.1, soft(E5, .25, 10))),
        'device-fail':    seq((0, soft(330, .2, 12)), (.13, soft(247, .32, 9))),
        'reminder':       seq((0, bell(D6, .5, 7)), (.16, bell(D6, .5, 7)), (.32, bell(G6, .8, 5))),
        'empty-bin':      crumple(),
        'battery-low':    seq((0, soft(659, .2, 10)), (.22, soft(659, .2, 10))),
    }
    for name, sig in sounds.items():
        save(name, sig)
    print(f'{len(sounds)} sounds in {OUT}')


if __name__ == '__main__':
    main()
