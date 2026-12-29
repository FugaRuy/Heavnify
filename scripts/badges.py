#!/usr/bin/env python3
"""Draws public/badges: the small pictures in the corner of the cover.
Discord cuts them to a circle. Needs rsvg-convert and ffmpeg."""
import math, pathlib, subprocess, tempfile

OUT = pathlib.Path(__file__).resolve().parent.parent / "public" / "badges"
SIZE = 128


def svg(bg, body):
    a, b = bg
    return (f'<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 64 64"><defs><linearGradient id="g" x1="0" y1="0" x2="1" y2="1">'
            f'<stop offset="0" stop-color="{a}"/><stop offset="1" stop-color="{b}"/></linearGradient></defs>'
            f'<rect width="64" height="64" fill="url(#g)"/>{body}</svg>')


HEART = "M32 48C20 39 14 33 14 25.5A9.3 9.3 0 0 1 32 22.5A9.3 9.3 0 0 1 50 25.5C50 33 44 39 32 48Z"
star = " ".join(f"{32 + r * math.sin(k * math.pi / 5):.2f},{31.5 - r * math.cos(k * math.pi / 5):.2f}" for k in range(10) for r in [20 if k % 2 == 0 else 9])

STILL = {
    "cassette": svg(("#f7b267", "#f25c54"), '<rect x="12" y="19" width="40" height="27" rx="4" fill="#2b2140"/><rect x="16" y="23" width="32" height="12" rx="2" fill="#fff3e0"/>'
                    '<circle cx="24" cy="29" r="3.6" fill="#2b2140"/><circle cx="40" cy="29" r="3.6" fill="#2b2140"/><rect x="28" y="27.2" width="8" height="3.6" fill="#f25c54"/><path d="M21 46L24 39H40L43 46Z" fill="#fff3e0"/>'),
    "headphones": svg(("#5b8def", "#6a4be0"), '<path d="M15 38V33A17 17 0 0 1 49 33V38" fill="none" stroke="#fff" stroke-width="4.4" stroke-linecap="round"/>'
                      '<rect x="12.5" y="34" width="10" height="16" rx="4.5" fill="#fff"/><rect x="41.5" y="34" width="10" height="16" rx="4.5" fill="#fff"/>'),
    "note": svg(("#2dd4bf", "#0e7490"), '<path d="M26 44V18.5L45 14.5V40" fill="none" stroke="#fff" stroke-width="4.2" stroke-linejoin="round"/><path d="M26 25.5L45 21.5" stroke="#fff" stroke-width="4.2"/>'
                '<ellipse cx="21.4" cy="44.6" rx="6.6" ry="5.2" fill="#fff"/><ellipse cx="40.4" cy="40.6" rx="6.6" ry="5.2" fill="#fff"/>'),
    "heart": svg(("#ff8fb1", "#e0366f"), f'<path d="{HEART}" fill="#fff"/>'),
    "brokenheart": svg(("#3a3a44", "#101014"), f'<path d="{HEART}" fill="#e5344f"/><path d="M33 19L28.5 28L35.5 32.5L30 39.5L32 49" fill="none" stroke="#18181d" stroke-width="3.2" stroke-linejoin="round"/>'),
    "star": svg(("#8b5cf6", "#4c1d95"), f'<polygon points="{star}" fill="#ffd75e" stroke="#ffd75e" stroke-width="3" stroke-linejoin="round"/>'),
    "moon": svg(("#27376b", "#0b1026"), '<path d="M42.5 41.5A17.5 17.5 0 1 1 31 14.6A14 14 0 0 0 42.5 41.5Z" fill="#f4edc9"/><circle cx="45" cy="21" r="1.9" fill="#fff"/><circle cx="50" cy="31" r="1.3" fill="#fff"/><circle cx="39.5" cy="28" r="1.3" fill="#fff"/>'),
    "flame": svg(("#431407", "#1c0a05"), '<path d="M33 10C35 20 47 24 47 38A15 15 0 0 1 17 38C17 31 21 28 23 22C26 24 27 27 27 29C31 25 33 18 33 10Z" fill="#ff7a1a"/><path d="M33 30C34 35 40 37 40 43.5A8 8 0 0 1 24 43.5C24 39 27 38 28 35C30 36 30.5 37.5 30.5 38.5C32 36.5 33 33.5 33 30Z" fill="#ffd75e"/>'),
}


def vinyl(t):
    grooves = "".join(f'<circle cx="32" cy="32" r="{r}" fill="none" stroke="#34343c" stroke-width="0.9"/>' for r in (28, 24.5, 21, 17.5))
    shine = "".join(f'<path d="M32 32L{32 + 31 * math.cos(a - .28):.2f} {32 + 31 * math.sin(a - .28):.2f}A31 31 0 0 1 {32 + 31 * math.cos(a + .28):.2f} {32 + 31 * math.sin(a + .28):.2f}Z" fill="#fff" opacity="0.17"/>'
                    for a in (-0.8, -0.8 + math.pi))
    label = (f'<g transform="rotate({360 * t:.2f} 32 32)"><circle cx="32" cy="32" r="12.5" fill="#e5344f"/><path d="M32 19.5A12.5 12.5 0 0 1 44.5 32H32Z" fill="#ffd1d8"/>'
             '<path d="M32 44.5A12.5 12.5 0 0 1 19.5 32H32Z" fill="#a81c36"/></g><circle cx="32" cy="32" r="2.6" fill="#141418"/>')
    return svg(("#141418", "#141418"), grooves + shine + label)


def equalizer(t):
    bars = ""
    for i, (n, p) in enumerate(((1, 0.0), (2, 0.35), (1, 0.6), (3, 0.15))):
        h = 12 + 20 * (0.5 + 0.5 * math.sin(2 * math.pi * (n * t + p)))
        bars += f'<rect x="{14.5 + i * 9.5:.1f}" y="{47 - h:.2f}" width="6.5" height="{h:.2f}" rx="2.2" fill="#34e07f"/>'
    return svg(("#12261b", "#0a120d"), bars)


def png(text, path):
    subprocess.run(["rsvg-convert", "-w", str(SIZE), "-h", str(SIZE), "-o", str(path)], input=text.encode(), check=True)


OUT.mkdir(parents=True, exist_ok=True)
for name, text in STILL.items():
    png(text, OUT / f"{name}.png")
for name, draw, frames, fps in (("vinyl", vinyl, 40, 20), ("equalizer", equalizer, 30, 20)):
    with tempfile.TemporaryDirectory() as d:
        for i in range(frames):
            png(draw(i / frames), pathlib.Path(d) / f"{i:03}.png")
        subprocess.run(["ffmpeg", "-loglevel", "error", "-y", "-framerate", str(fps), "-i", f"{d}/%03d.png", "-filter_complex",
                        "split[a][b];[a]palettegen=max_colors=64[p];[b][p]paletteuse=dither=none", "-loop", "0", str(OUT / f"{name}.gif")], check=True)
