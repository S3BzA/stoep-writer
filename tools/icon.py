"""Draws assets/icon.ico and assets/icon.png: one tile of the first screen's
pattern (crates/app/src/pattern/motifs.rs), whose petals are pen nibs.

Run it after changing the drawing: python tools/icon.py
"""

import math
import pathlib
import struct
import zlib

ASSETS = pathlib.Path(__file__).resolve().parent.parent / "assets"
CLAY, CREAM, SAND = (0x96, 0x54, 0x2E), (0xFB, 0xF4, 0xE2), (0xDD, 0xAF, 0x82)
FINE = 8  # Rows looked at within each pixel.

NIB = [
    [(0, 0.07), (0.02, 0.15), (0.07, 0.2), (0.078, 0.27)],
    [(0.078, 0.27), (0.083, 0.32), (0.05, 0.35), (0.045, 0.41)],
    [(0.045, 0.41), (0.015, 0.41), (-0.015, 0.41), (-0.045, 0.41)],
    [(-0.045, 0.41), (-0.05, 0.35), (-0.083, 0.32), (-0.078, 0.27)],
    [(-0.078, 0.27), (-0.07, 0.2), (-0.02, 0.15), (0, 0.07)],
]
LEAF = [
    [(0, 0.15), (0.07, 0.24), (0.07, 0.36), (0, 0.47)],
    [(0, 0.47), (-0.07, 0.36), (-0.07, 0.24), (0, 0.15)],
]


def outline(curves, wide=1.0):
    points = []
    for a, b, c, d in curves:
        for i in range(24):
            t = i / 24
            s = 1 - t
            x, y = (a[n] * s**3 + 3 * b[n] * s * s * t + 3 * c[n] * s * t * t + d[n] * t**3 for n in (0, 1))
            points.append((x * wide, y))
    return points


def circle(x, y, radius):
    return [(x + radius * math.cos(i * math.tau / 48), y + radius * math.sin(i * math.tau / 48)) for i in range(48)]


def bar(half, top, bottom):
    return [(-half, top), (half, top), (half, bottom), (-half, bottom)]


def rounded(half, radius):
    points = []
    for corner, (x, y) in enumerate([(1, 1), (-1, 1), (-1, -1), (1, -1)]):
        for i in range(17):
            angle = (corner + i / 16) * math.pi / 2
            points.append((x * (half - radius) + radius * math.cos(angle), y * (half - radius) + radius * math.sin(angle)))
    return points


def turned(points, eighths):
    sin, cos = math.sin(eighths * math.pi / 4), math.cos(eighths * math.pi / 4)
    return [(x * cos - y * sin, x * sin + y * cos) for x, y in points]


def shapes(size):
    """What is drawn, from back to front. Small icons keep only the nibs."""
    yield CLAY, rounded(0.5, 0.11)
    small = size < 40
    wide = 1.55 if small else 1.25
    slit = max(0.008, 0.5 / size)
    for quarter in range(0, 8, 2):
        if not small:
            yield SAND, turned(outline(LEAF, 1.1), quarter + 1)
        yield CREAM, turned(outline(NIB, wide), quarter)
        if size >= 24:
            yield CLAY, turned(bar(slit, 0.09, 0.25), quarter)
            yield CLAY, turned(circle(0, 0.25, max(0.022, 0.8 / size)), quarter)
    if not small:
        yield CREAM, circle(0, 0, 0.034)


def draw(size):
    """Red, green, blue and opacity of every pixel, row by row."""
    image = [[0.0] * 4 for _ in range(size * size)]
    zoom = size / 1.0
    for colour, points in shapes(size):
        points = [((x + 0.5) * zoom, (y + 0.5) * zoom) for x, y in points]
        edges = list(zip(points, points[1:] + points[:1]))
        for row in range(size):
            cover = [0.0] * size
            for part in range(FINE):
                y = row + (part + 0.5) / FINE
                cuts = sorted(
                    a[0] + (y - a[1]) * (b[0] - a[0]) / (b[1] - a[1]) for a, b in edges if (a[1] <= y) != (b[1] <= y)
                )
                for left, right in zip(cuts[::2], cuts[1::2]):
                    for x in range(max(int(left), 0), min(math.ceil(right), size)):
                        cover[x] += max(min(right, x + 1) - max(left, x), 0) / FINE
            for x, over in enumerate(cover):
                if over:
                    pixel = image[row * size + x]
                    alpha = over + pixel[3] * (1 - over)
                    for n in range(3):
                        pixel[n] = (colour[n] * over + pixel[n] * pixel[3] * (1 - over)) / alpha
                    pixel[3] = alpha
    return [(round(r), round(g), round(b), round(a * 255)) for r, g, b, a in image]


def png(size, pixels):
    def chunk(kind, data):
        return struct.pack(">I", len(data)) + kind + data + struct.pack(">I", zlib.crc32(kind + data))

    rows = b"".join(b"\0" + bytes(v for p in pixels[y * size : (y + 1) * size] for v in p) for y in range(size))
    head = struct.pack(">IIBBBBB", size, size, 8, 6, 0, 0, 0)
    return b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", head) + chunk(b"IDAT", zlib.compress(rows, 9)) + chunk(b"IEND", b"")


def bitmap(size, pixels):
    """As icons hold them: from the bottom up, with a mask that is not used."""
    head = struct.pack("<IiiHHIIiiII", 40, size, 2 * size, 1, 32, 0, 0, 0, 0, 0, 0)
    rows = (pixels[y * size : (y + 1) * size] for y in reversed(range(size)))
    return head + bytes(v for row in rows for r, g, b, a in row for v in (b, g, r, a)) + bytes((size + 31) // 32 * 4 * size)


def main():
    pictures = []
    for size in (16, 20, 24, 32, 40, 48, 64, 256):
        pixels = draw(size)
        pictures.append((size, png(size, pixels) if size == 256 else bitmap(size, pixels)))
    (ASSETS / "icon.png").write_bytes(pictures[-1][1])
    at = 6 + 16 * len(pictures)
    icon = struct.pack("<HHH", 0, 1, len(pictures))
    for size, data in pictures:
        icon += struct.pack("<BBBBHHII", size % 256, size % 256, 0, 0, 1, 32, len(data), at)
        at += len(data)
    (ASSETS / "icon.ico").write_bytes(icon + b"".join(data for _, data in pictures))


main()
