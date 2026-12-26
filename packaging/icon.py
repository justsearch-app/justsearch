#!/usr/bin/env python3
"""icon.py <out.ico> <side.bmp>: the drawn JustSearch icon, a page with one found line, in the window's own colours,
and the same as the picture beside the first and last page of the Windows setup."""
import sys
from PIL import Image, ImageDraw

SIZES = [16, 20, 24, 32, 40, 48, 64, 128, 256]


def draw(size):
    n = size * 8
    s = lambda v: v * n / 64
    image = Image.new("RGBA", (n, n), (0, 0, 0, 0))
    d = ImageDraw.Draw(image)
    d.rounded_rectangle([s(3), s(3), s(61), s(61)], s(14), fill="#205d54")
    small = size <= 24
    rows = [(19, 46), (32, 46), (45, 34)] if small else [(17, 47), (27, 41), (37, 47), (47, 33)]
    high = 3.6 if small else 2.4
    for i, (y, right) in enumerate(rows):
        found = i == (1 if small else 2)
        if found:
            d.rounded_rectangle([s(12), s(y - high * 1.9), s(52), s(y + high * 1.9)], s(2.5), fill="#f6dfa6")
        d.rounded_rectangle([s(17), s(y - high / 2), s(right), s(y + high / 2)], s(high / 2),
                            fill="#1c2526" if found else "#9ad5c2")
    return image.resize((size, size), Image.LANCZOS)


def side(width, height):
    n = 4
    image = Image.new("RGB", (width * n, height * n), "#205d54")
    d = ImageDraw.Draw(image)
    s = lambda v: v * n * width / 164
    d.rounded_rectangle([s(26), s(40), s(138), s(190)], s(7), fill="#fdfdfb")
    for y, right in [(60, 92), (78, 122), (92, 112), (106, 120), (124, 118), (142, 116), (156, 122), (170, 86)]:
        if y == 124:
            d.rounded_rectangle([s(36), s(y - 8), s(128), s(y + 8)], s(3), fill="#ffe07a")
        high = 3.2 if y in (60, 124) else 1.6
        d.rounded_rectangle([s(42), s(y - high), s(right), s(y + high)], s(high), fill="#1c2526" if y in (60, 124) else "#c9d3d0")
    return image.resize((width, height), Image.LANCZOS).quantize(64)


images = [draw(size) for size in SIZES]
images[-1].save(sys.argv[1], format="ICO", sizes=[(s, s) for s in SIZES], append_images=images[:-1])
side(328, 628).save(sys.argv[2])
