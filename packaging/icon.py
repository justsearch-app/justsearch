#!/usr/bin/env python3
"""icon.py <out.ico> <side.bmp>: the drawn JustSearch icon, quiet lines and the one you meant rising out of them,
and the same on a dark ground as the picture beside the first and last page of the Windows setup."""
import sys
from PIL import Image, ImageDraw

SIZES = [16, 20, 24, 32, 40, 48, 64, 128, 256]
# All in units of 512: the quiet lines (left, top, right, bottom), and both colour runs as from, to, colour, colour.
LINES = [(32, 32, 256, 96), (32, 128, 288, 192), (32, 320, 416, 384), (32, 416, 256, 480)]
QUIET = (0, 32), (0, 480), (0x74, 0x84, 0xFF), (0x52, 0x45, 0xDC)
FOUND = (130, 290), (470, 50), (0xFF, 0x7A, 0x45), (0xFF, 0xCF, 0x33)


def curve(a, b, c, d, steps=64):
    for i in range(steps + 1):
        t = i / steps
        u = 1 - t
        yield tuple(u**3 * p + 3 * u * u * t * q + 3 * u * t * t * r + t**3 * s for p, q, r, s in zip(a, b, c, d))


def run(n, colours):
    """A square of n pixels filled with a colour run; it is smooth, so 64 pixels are worked out and enlarged."""
    (x0, y0), (x1, y1), first, last = colours
    dx, dy = x1 - x0, y1 - y0
    small = Image.new("RGB", (64, 64))
    for y in range(64):
        for x in range(64):
            t = ((x * 8 + 4 - x0) * dx + (y * 8 + 4 - y0) * dy) / (dx * dx + dy * dy)
            t = min(1, max(0, t))
            small.putpixel((x, y), tuple(round(a + (b - a) * t) for a, b in zip(first, last)))
    return small.resize((n, n), Image.BICUBIC)


def draw(size):
    n = size * 8
    s = lambda *v: [x * n / 512 for x in v]
    # Pillow counts the last pixel in, so right and bottom are one less.
    box = lambda l, t, r, b: [*s(l, t), *(x - 1 for x in s(r, b))]
    image = Image.new("RGBA", (n, n), (0, 0, 0, 0))
    quiet, found = Image.new("L", (n, n)), Image.new("L", (n, n))
    d = ImageDraw.Draw(quiet)
    for line in LINES:
        d.rounded_rectangle(box(*line), s(32)[0], fill=255)
    d = ImageDraw.Draw(found)
    rising = [(128, 224), *curve((264, 224), (344, 224), (384, 172), (384, 92)), (384, 80), (480, 80),
              *curve((480, 92), (480, 216), (396, 288), (272, 288)), (128, 288)]
    d.polygon([tuple(s(*p)) for p in rising], fill=255)
    d.ellipse(box(96, 224, 160, 288), fill=255)
    d.ellipse(box(384, 32, 480, 128), fill=255)
    image.paste(run(n, QUIET), mask=quiet)
    image.paste(run(n, FOUND), mask=found)
    return image.resize((size, size), Image.BOX)


def side(width, height):
    image = Image.new("RGB", (width, height), "#17162b")
    mark = draw(width * 5 // 8)
    image.paste(mark, ((width - mark.width) // 2, (height - mark.height) * 2 // 5), mark)
    return image.quantize(256)


images = [draw(size) for size in SIZES]
images[-1].save(sys.argv[1], format="ICO", sizes=[(s, s) for s in SIZES], append_images=images[:-1])
side(328, 628).save(sys.argv[2])
