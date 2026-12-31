#!/usr/bin/env python3
"""Builds the Android launcher icons and the splash logo mask from the Spotify mark.

The official mark is a single SVG path (168 x 168 view box): a green disc with three
wave cut-outs. This script flattens that path once and rasterises it with supersampling
for the legacy launcher bitmaps and the splash shader's wave mask. It also writes the
adaptive icon layers as VectorDrawables.

Run from the repository root: python3 scripts/android-assets.py
"""
import bisect
import math
import os
import re
import struct
import zlib

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
RES = os.path.join(ROOT, "android", "res")
ASSETS = os.path.join(ROOT, "assets", "android")

# Spotify logo without text, 168 x 168 view box (Wikimedia Commons, public domain mark).
LOGO_PATH = (
    "m83.996 0.277c-46.249 0-83.743 37.493-83.743 83.742 0 46.251 37.494 83.741 "
    "83.743 83.741 46.254 0 83.744-37.49 83.744-83.741 0-46.246-37.49-83.738-83.745-83.738"
    "l0.001-0.004zm38.404 120.78c-1.5 2.46-4.72 3.24-7.18 1.73-19.662-12.01-44.414-14.73-73.564-8.07"
    "-2.809 0.64-5.609-1.12-6.249-3.93-0.643-2.81 1.11-5.61 3.926-6.25 31.9-7.291 59.263-4.15 "
    "81.337 9.34 2.46 1.51 3.24 4.72 1.73 7.18zm10.25-22.805c-1.89 3.075-5.91 4.045-8.98 2.155"
    "-22.51-13.839-56.823-17.846-83.448-9.764-3.453 1.043-7.1-0.903-8.148-4.35-1.04-3.453 0.907-7.093 "
    "4.354-8.143 30.413-9.228 68.222-4.758 94.072 11.127 3.07 1.89 4.04 5.91 2.15 8.976v-0.001z"
    "m0.88-23.744c-26.99-16.031-71.52-17.505-97.289-9.684-4.138 1.255-8.514-1.081-9.768-5.219"
    "-1.254-4.14 1.08-8.513 5.221-9.771 29.581-8.98 78.756-7.245 109.83 11.202 3.73 2.209 4.95 "
    "7.016 2.74 10.733-2.2 3.722-7.02 4.949-10.73 2.739z"
)

GREEN = (0x1E, 0xD7, 0x60)
BLACK = (0, 0, 0)

TOKEN = re.compile(r"[a-zA-Z]|-?(?:\d+\.?\d*|\.\d+)(?:[eE][-+]?\d+)?")


def parse_path(d):
    """Flattens an SVG path of M/m, L/l, H/h, V/v, C/c, Z/z commands into closed polygons."""
    tokens = TOKEN.findall(d)
    i = 0
    subpaths = []
    current = []
    x = y = sx = sy = 0.0
    cmd = None
    while i < len(tokens):
        t = tokens[i]
        if t.isalpha():
            cmd = t
            i += 1
            if cmd in "zZ":
                if current:
                    subpaths.append(current)
                    current = []
                x, y = sx, sy
                continue
        if cmd is None:
            raise ValueError("path data without a command")
        rel = cmd.islower()
        c = cmd.upper()
        if c == "M":
            nx, ny = float(tokens[i]), float(tokens[i + 1])
            i += 2
            if rel:
                nx += x
                ny += y
            x, y = nx, ny
            sx, sy = x, y
            if current:
                subpaths.append(current)
            current = [(x, y)]
            cmd = "l" if rel else "L"
        elif c == "L":
            nx, ny = float(tokens[i]), float(tokens[i + 1])
            i += 2
            if rel:
                nx += x
                ny += y
            x, y = nx, ny
            current.append((x, y))
        elif c == "H":
            nx = float(tokens[i])
            i += 1
            if rel:
                nx += x
            x = nx
            current.append((x, y))
        elif c == "V":
            ny = float(tokens[i])
            i += 1
            if rel:
                ny += y
            y = ny
            current.append((x, y))
        elif c == "C":
            x1, y1, x2, y2, nx, ny = (float(v) for v in tokens[i:i + 6])
            i += 6
            if rel:
                x1 += x
                y1 += y
                x2 += x
                y2 += y
                nx += x
                ny += y
            steps = 24
            for k in range(1, steps + 1):
                u = k / steps
                a = (1 - u) ** 3
                b = 3 * (1 - u) ** 2 * u
                cc = 3 * (1 - u) * u * u
                dd = u ** 3
                px = a * x + b * x1 + cc * x2 + dd * nx
                py = a * y + b * y1 + cc * y2 + dd * ny
                current.append((px, py))
            x, y = nx, ny
        else:
            raise ValueError("unsupported path command " + cmd)
    if current:
        subpaths.append(current)
    return subpaths


def inside(poly, px, py):
    """Even-odd point in polygon."""
    result = False
    j = len(poly) - 1
    for i in range(len(poly)):
        xi, yi = poly[i]
        xj, yj = poly[j]
        if (yi > py) != (yj > py):
            xint = xi + (py - yi) * (xj - xi) / (yj - yi)
            if px < xint:
                result = not result
        j = i
    return result


def polygon_path(poly):
    """Absolute SVG path data for a flattened polygon."""
    parts = ["M%.3f %.3f" % poly[0]]
    parts.extend("L%.3f %.3f" % p for p in poly[1:])
    parts.append("Z")
    return " ".join(parts)


SUBPATHS = parse_path(LOGO_PATH)
DISC = SUBPATHS[0]
WAVES = SUBPATHS[1:]
WAVE_POLY = [p for w in WAVES for p in [w]]
# Waves as one simple polygon list; the three waves do not overlap, so even-odd works.
ALL_WAVES = WAVES


def in_waves(px, py):
    return any(inside(w, px, py) for w in ALL_WAVES)


def write_png(path, width, height, rgba):
    """Writes an 8-bit RGBA PNG with zlib compression."""
    def chunk(tag, data):
        c = struct.pack(">I", len(data)) + tag + data
        return c + struct.pack(">I", zlib.crc32(tag + data) & 0xFFFFFFFF)
    raw = bytearray()
    stride = width * 4
    for y in range(height):
        raw.append(0)
        raw.extend(rgba[y * stride:(y + 1) * stride])
    data = b"\x89PNG\r\n\x1a\n"
    data += chunk(b"IHDR", struct.pack(">IIBBBBB", width, height, 8, 6, 0, 0, 0))
    data += chunk(b"IDAT", zlib.compress(bytes(raw), 9))
    data += chunk(b"IEND", b"")
    with open(path, "wb") as f:
        f.write(data)


def row_crossings(poly, y):
    """Sorted x positions where the polygon's edges cross the scan line y."""
    xs = []
    j = len(poly) - 1
    for i in range(len(poly)):
        xi, yi = poly[i]
        xj, yj = poly[j]
        if (yi > y) != (yj > y):
            xs.append(xi + (y - yi) * (xj - xi) / (yj - yi))
        j = i
    xs.sort()
    return xs


def inside_x(xs, x):
    """Even-odd inside test from sorted crossings of one scan line."""
    return (len(xs) - bisect.bisect_right(xs, x)) % 2 == 1


def raster_logo(size, tile):
    """Rasterises the launcher icon. With `tile` the whole square is green and the
    waves keep their place in the mark; without it the green disc sits on a clear
    background, so the launcher shows a circle and never a green square."""
    ss = 4
    out = bytearray(size * size * 4)
    scale = 168.0 / size
    # Coverage per pixel: (green, black, alpha) accumulated over the sub-samples.
    for py in range(size):
        g = [0] * size
        k = [0] * size
        a = [0] * size
        for sy in range(ss):
            y = (py + (sy + 0.5) / ss) * scale
            disc_xs = row_crossings(DISC, y)
            wave_xs = [row_crossings(w, y) for w in ALL_WAVES]
            for px in range(size):
                for sx in range(ss):
                    x = (px + (sx + 0.5) / ss) * scale
                    waves = any(inside_x(xs, x) for xs in wave_xs if xs)
                    if tile:
                        a[px] += 1
                        if waves:
                            k[px] += 1
                        else:
                            g[px] += 1
                    elif inside_x(disc_xs, x):
                        a[px] += 1
                        if waves:
                            k[px] += 1
                        else:
                            g[px] += 1
        n = ss * ss
        for px in range(size):
            idx = (py * size + px) * 4
            an = a[px]
            if an == 0:
                out[idx:idx + 4] = b"\x00\x00\x00\x00"
            else:
                out[idx] = (GREEN[0] * g[px]) // an
                out[idx + 1] = (GREEN[1] * g[px]) // an
                out[idx + 2] = (GREEN[2] * g[px]) // an
                out[idx + 3] = (an * 255) // n
    return out


def vector_drawable(width, height, viewport_w, viewport_h, body):
    return (
        '<?xml version="1.0" encoding="utf-8"?>\n'
        '<vector xmlns:android="http://schemas.android.com/apk/res/android"\n'
        '    android:width="%ddp"\n    android:height="%ddp"\n'
        '    android:viewportWidth="%d"\n    android:viewportHeight="%d">\n%s</vector>\n'
        % (width, height, viewport_w, viewport_h, body)
    )


def main():
    os.makedirs(os.path.join(RES, "drawable"), exist_ok=True)
    os.makedirs(os.path.join(RES, "mipmap-anydpi-v26"), exist_ok=True)
    os.makedirs(os.path.join(RES, "mipmap-anydpi-v33"), exist_ok=True)
    os.makedirs(ASSETS, exist_ok=True)

    # Adaptive icon: the launcher shows a 72 dp circle of the 108 dp layers. The
    # foreground holds the whole mark: a green disc (radius 36 dp) with the black
    # waves, and a clear background outside the disc. The background layer is
    # transparent, so the launcher draws the circle and never a green square.
    scale = 36.0 / 84.0
    off = 54.0 - 84.0 * scale
    disc_path = (
        '        <path android:fillColor="#1ED760" android:pathData="%s" />\n' % polygon_path(DISC)
    )
    waves = "\n".join(
        '        <path android:fillColor="#000000" android:pathData="%s" />' % polygon_path(w)
        for w in WAVES
    )
    fg = (
        '    <group android:translateX="%.5f" android:translateY="%.5f"\n'
        '        android:scaleX="%.7f" android:scaleY="%.7f">\n%s%s\n    </group>\n'
        % (off, off, scale, scale, disc_path, waves)
    )
    with open(os.path.join(RES, "drawable", "ic_launcher_foreground.xml"), "w") as f:
        f.write(vector_drawable(108, 108, 108, 108, fg))

    mono = (
        '    <group android:translateX="%.5f" android:translateY="%.5f"\n'
        '        android:scaleX="%.7f" android:scaleY="%.7f">\n'
        '        <path android:fillColor="#FFFFFF" android:fillType="evenOdd"\n'
        '            android:pathData="%s" />\n    </group>\n'
        % (off, off, scale, scale, " ".join(polygon_path(p) for p in SUBPATHS))
    )
    with open(os.path.join(RES, "drawable", "ic_launcher_monochrome.xml"), "w") as f:
        f.write(vector_drawable(108, 108, 108, 108, mono))

    adaptive26 = (
        '<?xml version="1.0" encoding="utf-8"?>\n'
        '<adaptive-icon xmlns:android="http://schemas.android.com/apk/res/android">\n'
        '    <background android:drawable="@color/ic_launcher_background" />\n'
        '    <foreground android:drawable="@drawable/ic_launcher_foreground" />\n'
        '</adaptive-icon>\n'
    )
    with open(os.path.join(RES, "mipmap-anydpi-v26", "ic_launcher.xml"), "w") as f:
        f.write(adaptive26)
    adaptive33 = (
        '<?xml version="1.0" encoding="utf-8"?>\n'
        '<adaptive-icon xmlns:android="http://schemas.android.com/apk/res/android">\n'
        '    <background android:drawable="@color/ic_launcher_background" />\n'
        '    <foreground android:drawable="@drawable/ic_launcher_foreground" />\n'
        '    <monochrome android:drawable="@drawable/ic_launcher_monochrome" />\n'
        '</adaptive-icon>\n'
    )
    with open(os.path.join(RES, "mipmap-anydpi-v33", "ic_launcher.xml"), "w") as f:
        f.write(adaptive33)

    for density, size in (("mdpi", 48), ("hdpi", 72), ("xhdpi", 96), ("xxhdpi", 144), ("xxxhdpi", 192)):
        folder = os.path.join(RES, "mipmap-" + density)
        os.makedirs(folder, exist_ok=True)
        write_png(os.path.join(folder, "ic_launcher.png"), size, size, raster_logo(size, tile=False))

    # Splash mask for the GPU shader: 512 x 512, white where the waves are.
    mask_size = 512
    ss = 2
    mask = bytearray(mask_size * mask_size)
    scale = 168.0 / mask_size
    for py in range(mask_size):
        hits = [0] * mask_size
        for sy in range(ss):
            y = (py + (sy + 0.5) / ss) * scale
            wave_xs = [row_crossings(w, y) for w in ALL_WAVES]
            for px in range(mask_size):
                for sx in range(ss):
                    x = (px + (sx + 0.5) / ss) * scale
                    if any(inside_x(xs, x) for xs in wave_xs if xs):
                        hits[px] += 1
        for px in range(mask_size):
            mask[py * mask_size + px] = (hits[px] * 255) // (ss * ss)
    with open(os.path.join(ASSETS, "splash_waves.r8"), "wb") as f:
        f.write(mask)

    # Small preview of the mark for quick checks.
    preview = raster_logo(192, tile=False)
    write_png(os.path.join(ASSETS, "logo_preview.png"), 192, 192, preview)
    # The adaptive icon as the launcher composes it: the whole 108 dp layer is shown at
    # 4x (432 px); the green disc is the 72 dp visible circle in the middle.
    layer = raster_logo(288, tile=False)
    side = 432
    composed = bytearray(side * side * 4)
    ox = (side - 288) // 2
    for y in range(288):
        dst = ((y + ox) * side + ox) * 4
        composed[dst:dst + 288 * 4] = layer[y * 288 * 4:(y + 1) * 288 * 4]
    write_png(os.path.join(ASSETS, "launcher_adaptive_preview.png"), side, side, composed)
    print("wrote Android icons and splash mask")


if __name__ == "__main__":
    main()
