#!/usr/bin/env python3
"""Makes Patzer's sounds from scratch: no recordings, nothing to license.

    python3 scripts/make_sounds.py [felt|wood] [folder]     default: felt assets/sounds

Needs numpy. The files are built into the app, so run this and then cargo build.
"""
import sys
import wave
from pathlib import Path

import numpy as np

RATE = 44100


def t(seconds):
    return np.arange(int(RATE * seconds)) / RATE


def band(noise, low, high):
    """Keeps the noise between two frequencies, with soft edges."""
    spectrum = np.fft.rfft(noise)
    f = np.fft.rfftfreq(len(noise), 1 / RATE)
    spectrum *= 1 / (1 + (low / np.maximum(f, 1)) ** 4) / (1 + (f / high) ** 4)
    return np.fft.irfft(spectrum, len(noise))


def knock(rng, pitch=1.0, hard=1.0, soft=False):
    """A wooden piece set down on a wooden board."""
    x = t(0.16)
    # What rings: the piece and the board, each mode (Hz, loudness, seconds to fade).
    modes = [(190, 0.55, 0.022), (430, 1.0, 0.016), (1120, 0.45, 0.009), (2350, 0.20, 0.004)]
    if soft:  # a felt base: lower, rounder, almost no click
        modes = [(150, 0.9, 0.028), (340, 1.0, 0.018), (820, 0.18, 0.007)]
    out = sum(a * np.sin(2 * np.pi * f * pitch * x) * np.exp(-x / d) for f, a, d in modes)
    click = band(rng.standard_normal(len(x)), 900, 2200 if soft else 6500) * np.exp(-x / 0.0022)
    out = out + click * (0.35 if soft else 1.1) * hard
    return out * np.minimum(1, x / (0.003 if soft else 0.0006))


def note(freq, seconds, soft=False):
    """A struck wooden bar, like a marimba; `soft` is nearer to a music box."""
    x = t(seconds)
    partials = [(1, 1.0, 0.34), (3.93, 0.22, 0.07), (9.2, 0.06, 0.02)]
    if soft:
        partials = [(1, 1.0, 0.42), (2.0, 0.12, 0.2), (5.4, 0.05, 0.03)]
    out = sum(a * np.sin(2 * np.pi * freq * m * x) * np.exp(-x / (d * seconds / 0.7)) for m, a, d in partials)
    return out * np.minimum(1, x / 0.005)


def place(parts, seconds):
    """Mixes (start in seconds, loudness, sound) into one."""
    out = np.zeros(int(RATE * seconds))
    for start, loud, sound in parts:
        i = int(RATE * start)
        n = min(len(sound), len(out) - i)
        out[i : i + n] += loud * sound[:n]
    return out


def room(dry):
    """A few quiet, dull echoes, so it does not sound like it happens inside the computer."""
    dull = band(dry, 60, 2600)
    wet = place([(d, g, dull) for d, g in [(0.011, 0.16), (0.019, 0.11), (0.031, 0.08), (0.047, 0.05)]], len(dry) / RATE)
    return dry + wet


def finish(sound, peak):
    sound = room(sound)
    sound = sound * peak / np.abs(sound).max()
    fade = int(RATE * 0.02)
    sound[-fade:] *= np.linspace(1, 0, fade)
    return sound


def sounds(style):
    rng = np.random.default_rng(7)
    soft = style == "felt"
    k = lambda **kw: knock(rng, soft=soft, **kw)
    n = lambda f, s: note(f, s, soft=soft)
    C5, E5, G5, A5, C6, D6 = 523.25, 659.25, 783.99, 880.0, 1046.5, 1174.66
    return {
        "move": finish(place([(0, 1, k())], 0.20), 0.55),
        # The taken piece is knocked away, then the taker lands.
        "capture": finish(place([(0, 0.6, k(pitch=1.45, hard=1.6)), (0.045, 1, k(pitch=0.85, hard=1.3))], 0.26), 0.75),
        "check": finish(place([(0, 1, k()), (0.02, 0.45, n(A5, 0.4)), (0.11, 0.4, n(D6, 0.45))], 0.6), 0.6),
        "start": finish(place([(0, 0.8, n(C5, 0.6)), (0.10, 0.8, n(G5, 0.6)), (0.20, 0.9, n(C6, 0.8))], 1.05), 0.5),
        "end": finish(place([(0, 0.8, n(G5, 0.5)), (0.13, 0.8, n(E5, 0.6)), (0.26, 0.9, n(C5, 1.0)), (0.26, 0.45, n(C5 / 2, 1.0))], 1.35), 0.5),
        "lowtime": finish(place([(0, 1, k(pitch=2.1, hard=0.8)), (0.16, 1, k(pitch=2.1, hard=0.8))], 0.36), 0.7),
    }


def write(path, sound):
    with wave.open(str(path), "wb") as f:
        f.setnchannels(1)
        f.setsampwidth(2)
        f.setframerate(RATE)
        f.writeframes((sound * 32767).astype("<i2").tobytes())


if __name__ == "__main__":
    style = sys.argv[1] if len(sys.argv) > 1 else "felt"
    folder = Path(sys.argv[2] if len(sys.argv) > 2 else "assets/sounds")
    folder.mkdir(parents=True, exist_ok=True)
    made = sounds(style)
    for name, sound in made.items():
        write(folder / f"{name}.wav", sound)
    if len(sys.argv) > 3:
        # Everything in the order of a game, to listen to in one go.
        order = ["start", "move", "move", "move", "capture", "move", "check", "lowtime", "end"]
        gap = np.zeros(int(RATE * 0.55))
        write(Path(sys.argv[3]), np.concatenate([p for name in order for p in (made[name], gap)]))
