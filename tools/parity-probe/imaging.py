"""Decoding, aligning and diffing two viewport shots, with the standard library.

JPEG/PNG decoding is the one thing Python's standard library can't do, so it
goes through Pillow when installed, else the OS's own converter (`sips` on
macOS, ImageMagick `convert` elsewhere) to an uncompressed BMP read here.
"""

import os
import shutil
import struct
import subprocess
import sys
import tempfile
import zlib

HEIGHT = 360

try:
    from PIL import Image  # optional
except ImportError:
    Image = None


class Picture:
    def __init__(self, width, height, pixels):
        self.width, self.height, self.pixels = width, height, pixels  # pixels: bytearray RGB

    def at(self, x, y):
        i = (y * self.width + x) * 3
        return self.pixels[i], self.pixels[i + 1], self.pixels[i + 2]


def decoder():
    """Which decoder this machine has, or None with why."""
    if Image is not None:
        return "pillow"
    if sys.platform == "darwin" and shutil.which("sips"):
        return "sips"
    for tool in ("magick", "convert"):
        if shutil.which(tool):
            return tool
    return None


def load(path, height=HEIGHT):
    """The image at `path`, scaled to `height` rows, aspect kept."""
    kind = decoder()
    if kind == "pillow":
        image = Image.open(path).convert("RGB")
        width = max(1, round(image.width * height / image.height))
        image = image.resize((width, height), Image.BOX)
        return Picture(width, height, bytearray(image.tobytes()))
    if kind is None:
        raise RuntimeError(
            "no image decoder: install Pillow (python3 -m pip install --user Pillow) "
            "or ImageMagick"
        )
    with tempfile.TemporaryDirectory() as scratch:
        out = os.path.join(scratch, "shot.bmp")
        if kind == "sips":
            command = ["sips", "-s", "format", "bmp", "--resampleHeight", str(height), path, "--out", out]
        else:
            command = [kind, path, "-resize", f"x{height}", "-type", "TrueColor", f"bmp3:{out}"]
        subprocess.run(command, check=True, capture_output=True)
        with open(out, "rb") as file:
            return read_bmp(file.read())


def read_bmp(data):
    offset = struct.unpack_from("<I", data, 10)[0]
    width, height = struct.unpack_from("<ii", data, 18)
    bits = struct.unpack_from("<H", data, 28)[0]
    if bits not in (24, 32):
        raise RuntimeError(f"unsupported BMP depth {bits}")
    step = bits // 8
    stride = (width * step + 3) & ~3
    flipped = height > 0
    height = abs(height)
    pixels = bytearray(width * height * 3)
    for y in range(height):
        row = offset + (height - 1 - y if flipped else y) * stride
        for x in range(width):
            b, g, r = data[row + x * step : row + x * step + 3]
            i = (y * width + x) * 3
            pixels[i : i + 3] = bytes((r, g, b))
    return Picture(width, height, pixels)


def crop_width(picture, width):
    """The centre `width` columns: both editors keep a 70 degree vertical field
    of view, so trimming the sides of the wider shot lines the two up."""
    if picture.width <= width:
        return picture
    left = (picture.width - width) // 2
    pixels = bytearray()
    for y in range(picture.height):
        start = (y * picture.width + left) * 3
        pixels += picture.pixels[start : start + width * 3]
    return Picture(width, picture.height, pixels)


def luma(r, g, b):
    return 0.2126 * r + 0.7152 * g + 0.0722 * b


def compare(studio, rbxn):
    """Aligns two shots and measures how far apart they are.

    Returns (metrics, heatmap) where heatmap is a Picture of the per-pixel
    difference.
    """
    width = min(studio.width, rbxn.width)
    studio, rbxn = crop_width(studio, width), crop_width(rbxn, width)
    height = min(studio.height, rbxn.height)
    n = width * height
    total = bad = 0
    sum_luma = [0.0, 0.0]
    sum_rgb = [[0, 0, 0], [0, 0, 0]]
    cells = [[0.0] * 4 for _ in range(4)]
    heat = bytearray(n * 3)
    for y in range(height):
        for x in range(width):
            a, b = studio.at(x, y), rbxn.at(x, y)
            d = (abs(a[0] - b[0]) + abs(a[1] - b[1]) + abs(a[2] - b[2])) / 3
            total += d
            if d > 32:
                bad += 1
            sum_luma[0] += luma(*a)
            sum_luma[1] += luma(*b)
            for c in range(3):
                sum_rgb[0][c] += a[c]
                sum_rgb[1][c] += b[c]
            cells[y * 4 // height][x * 4 // width] += d
            heat[(y * width + x) * 3 : (y * width + x) * 3 + 3] = heat_colour(d)
    per_cell = n / 16
    worst = max(((cells[r][c] / per_cell, r, c) for r in range(4) for c in range(4)))
    rows = ("top", "upper-middle", "lower-middle", "bottom")
    cols = ("left", "centre-left", "centre-right", "right")
    metrics = {
        "mean_abs_diff": round(total / n, 2),
        "pixels_off_pct": round(100 * bad / n, 1),
        "luma_studio": round(sum_luma[0] / n, 1),
        "luma_rbxn": round(sum_luma[1] / n, 1),
        "luma_delta": round((sum_luma[1] - sum_luma[0]) / n, 1),
        "rgb_studio": [round(v / n) for v in sum_rgb[0]],
        "rgb_rbxn": [round(v / n) for v in sum_rgb[1]],
        "worst_region": f"{rows[worst[1]]} {cols[worst[2]]}",
        "worst_region_diff": round(worst[0], 1),
        "compared_size": [width, height],
    }
    return metrics, (studio, rbxn, Picture(width, height, heat))


def heat_colour(d):
    """Black (same) through red to yellow and white (far apart)."""
    t = min(1.0, d / 96)
    return bytes((min(255, int(t * 3 * 255)), max(0, min(255, int((t * 3 - 1) * 255))), max(0, min(255, int((t * 3 - 2) * 255)))))


def side_by_side(pictures, gap=6):
    height = min(p.height for p in pictures)
    width = sum(p.width for p in pictures) + gap * (len(pictures) - 1)
    pixels = bytearray(b"\x20" * (width * height * 3))
    left = 0
    for picture in pictures:
        for y in range(height):
            src = y * picture.width * 3
            dst = (y * width + left) * 3
            pixels[dst : dst + picture.width * 3] = picture.pixels[src : src + picture.width * 3]
        left += picture.width + gap
    return Picture(width, height, pixels)


def write_png(path, picture):
    raw = bytearray()
    stride = picture.width * 3
    for y in range(picture.height):
        raw.append(0)
        raw += picture.pixels[y * stride : (y + 1) * stride]

    def chunk(kind, body):
        return struct.pack(">I", len(body)) + kind + body + struct.pack(">I", zlib.crc32(kind + body) & 0xFFFFFFFF)

    with open(path, "wb") as file:
        file.write(b"\x89PNG\r\n\x1a\n")
        file.write(chunk(b"IHDR", struct.pack(">IIBBBBB", picture.width, picture.height, 8, 2, 0, 0, 0)))
        file.write(chunk(b"IDAT", zlib.compress(bytes(raw), 6)))
        file.write(chunk(b"IEND", b""))
