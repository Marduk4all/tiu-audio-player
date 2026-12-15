#!/usr/bin/env python3
"""Zeichnet das Programm-Icon des TIU Audio Players (Schallplatte mit Röhrensockel als Etikett, Tonarm auf der Platte).

Farben wie bei TIU Audio Ducker und Leveler: Verlauf Indigo -> Türkis, Gold als Akzent.
Aufruf (im Ordner player):  python3 assets/make_icon.py   ->  assets/icon.png (1024 x 1024)
Braucht Pillow. Die gleiche Zeichnung liegt als Vektor in assets/icon.svg (Referenz).
"""
import math
import os
from PIL import Image, ImageDraw

HERE = os.path.dirname(os.path.abspath(__file__))
OUT = 1024
K = 4                       # Überabtastung für glatte Kanten
N = OUT * K
S = 824 / 180 * K           # Einheiten der 180er-Zeichnung -> Pixel
OFF = 100 * K               # Rand wie bei den TIU-Icons (100 .. 924 von 1024)

TOP, BOTTOM = (0x4C, 0x3B, 0xCF), (0x12, 0xB5, 0xA6)
GOLD, WHITE, DARK, RING = (0xFF, 0xC8, 0x57), (255, 255, 255), (0x1B, 0x15, 0x60), (0x9A, 0x8F, 0xF0)


def p(x, y):
    return (OFF + x * S, OFF + y * S)


def circle(layer, cx, cy, r, fill=None, outline=None, width=0):
    d = ImageDraw.Draw(layer)
    (x, y), rr = p(cx, cy), r * S
    d.ellipse([x - rr, y - rr, x + rr, y + rr], fill=fill, outline=outline, width=int(width * S) if width else 0)


def over(img, layer):
    return Image.alpha_composite(img, layer)


def new():
    return Image.new("RGBA", (N, N), (0, 0, 0, 0))


img = new()
# Schatten wie bei den TIU-Icons: schwarz, 18 %, 12 Pixel nach unten
sh = new()
ImageDraw.Draw(sh).rounded_rectangle([100 * K, 112 * K, 924 * K, 936 * K], radius=185 * K, fill=(0, 0, 0, int(255 * 0.18)))
img = over(img, sh)
# Grund mit senkrechtem Verlauf
grad = Image.new("RGBA", (N, N), (0, 0, 0, 0))
gd = ImageDraw.Draw(grad)
for y in range(100 * K, 924 * K):
    u = (y - 100 * K) / (824 * K)
    gd.line([(0, y), (N, y)], fill=tuple(round(TOP[i] + (BOTTOM[i] - TOP[i]) * u) for i in range(3)) + (255,))
mask = Image.new("L", (N, N), 0)
ImageDraw.Draw(mask).rounded_rectangle([100 * K, 100 * K, 924 * K, 924 * K], radius=185 * K, fill=255)
grad.putalpha(mask)
img = over(img, grad)

cx, cy = 90, 90
rec = new()
circle(rec, cx, cy, 78, fill=WHITE + (int(255 * 0.26),))
img = over(img, rec)
for r in (69, 60, 51, 43):
    ring = new()
    circle(ring, cx, cy, r, outline=WHITE + (int(255 * 0.55),), width=1.5)
    img = over(img, ring)
lab = new()
circle(lab, cx, cy, 36, fill=GOLD + (255,))
for k in range(1, 10):
    a = math.radians(36 * k)
    circle(lab, cx + 26 * math.sin(a), cy - 26 * math.cos(a), 3.6, fill=TOP + (255,))
circle(lab, cx, cy, 5.5, fill=TOP + (255,))
img = over(img, lab)

# Tonarm: von der Drehachse oben rechts auf die Rillen der Platte
px, py, nx, ny = 152, 26, 132, 112
arm = new()
ad = ImageDraw.Draw(arm)
w = 6 * S
ad.line([p(px, py), p(nx, ny)], fill=WHITE + (255,), width=int(w))
circle(arm, px, py, 3, fill=WHITE + (255,))
circle(arm, nx, ny, 3, fill=WHITE + (255,))
ang = math.atan2(ny - py, nx - px)
ux, uy = math.cos(ang), math.sin(ang)
vx, vy = -uy, ux
corners = [(nx - 15 * ux - 5 * vx, ny - 15 * uy - 5 * vy), (nx - 5 * vx, ny - 5 * vy), (nx + 5 * vx, ny + 5 * vy), (nx - 15 * ux + 5 * vx, ny - 15 * uy + 5 * vy)]
ad.polygon([p(x, y) for x, y in corners], fill=WHITE + (255,))
circle(arm, px, py, 11, fill=WHITE + (255,))
circle(arm, px, py, 4, fill=TOP + (255,))
img = over(img, arm)

img.resize((OUT, OUT), Image.LANCZOS).save(os.path.join(HERE, "icon.png"))
print("assets/icon.png geschrieben")
