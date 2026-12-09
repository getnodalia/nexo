#!/usr/bin/env python3
# SPDX-License-Identifier: MIT OR Apache-2.0
"""Draw Nexo's placeholder icon: a traceability graph (a requirement, what satisfies it and what
verifies it) in white on Nexo's olive, #6C8F2A. Original work, drawn here; it stands in until the
portrait icon Daniel confirms replaces it (see ATTRIBUTION.md).

Usage: packaging/placeholder-icon.py   (needs Python 3 with Pillow 12 or later)
Writes assets/icons/nexo-1024.png and the Linux sizes under assets/icons/hicolor/."""
import os
from PIL import Image, ImageDraw

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
OLIVE = (0x6C, 0x8F, 0x2A, 255)
WHITE = (255, 255, 255, 255)
S = 4096  # drawn large, then reduced, for smooth edges

im = Image.new("RGBA", (S, S), (0, 0, 0, 0))
d = ImageDraw.Draw(im)
margin = int(S * 0.06)
d.rounded_rectangle([margin, margin, S - margin, S - margin], radius=int(S * 0.22), fill=OLIVE)

def p(x, y):
    return (int(S * x), int(S * y))

top, left, right, base = p(0.5, 0.29), p(0.29, 0.66), p(0.71, 0.66), p(0.5, 0.78)
w = int(S * 0.032)
for a, b in [(top, left), (top, right), (left, base), (right, base)]:
    d.line([a, b], fill=WHITE, width=w)
r = int(S * 0.085)
for c in (top, left, right):
    d.ellipse([c[0] - r, c[1] - r, c[0] + r, c[1] + r], fill=WHITE)
    d.ellipse([c[0] - r // 2, c[1] - r // 2, c[0] + r // 2, c[1] + r // 2], fill=OLIVE)
rb = int(S * 0.06)
d.rounded_rectangle([base[0] - rb, base[1] - rb, base[0] + rb, base[1] + rb], radius=int(rb * 0.35), fill=WHITE)

master = im.resize((1024, 1024), Image.Resampling.LANCZOS)
os.makedirs(os.path.join(ROOT, "assets/icons"), exist_ok=True)
master.save(os.path.join(ROOT, "assets/icons/nexo-1024.png"))
for size in (16, 32, 48, 64, 128, 256, 512):
    out = os.path.join(ROOT, f"assets/icons/hicolor/{size}x{size}/apps")
    os.makedirs(out, exist_ok=True)
    master.resize((size, size), Image.Resampling.LANCZOS).save(
        os.path.join(out, "dev.danielmiguelt.Nexo.png")
    )
os.makedirs(os.path.join(ROOT, "assets/app-icon"), exist_ok=True)
master.save(os.path.join(ROOT, "assets/app-icon/nexo.ico"), sizes=[(s, s) for s in (16, 24, 32, 48, 64, 128, 256)])
master.save(os.path.join(ROOT, "assets/app-icon/nexo.icns"), format="ICNS")
print("done")
