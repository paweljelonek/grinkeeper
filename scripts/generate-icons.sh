#!/bin/sh
# Regenerates the bitmap icons from the SVG sources.
# Needs python3 and resvg (cargo install resvg).
set -eu
cd "$(dirname "$0")/../assets"
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT

resvg -w 256 icon.svg icon-256.png
resvg -w 64 icon.svg tray-active.png
resvg -w 64 icon-paused.svg tray-paused.png

for size in 16 24 32 48 64 128 256 512 1024; do
    resvg -w "$size" icon.svg "$work/$size.png"
done
python3 - "$work" <<'PYTHON'
import pathlib, struct, sys, zlib


def png(size):
    return pathlib.Path(sys.argv[1], f"{size}.png").read_bytes()


def pixels(content):
    """Decodes an 8-bit RGBA PNG without interlacing, as written by resvg."""
    offset, data = 8, b""
    while offset < len(content):
        length, kind = struct.unpack(">I4s", content[offset : offset + 8])
        chunk = content[offset + 8 : offset + 8 + length]
        if kind == b"IHDR":
            width, height, *form = struct.unpack(">IIBBBBB", chunk)
            assert form == [8, 6, 0, 0, 0], "not a plain RGBA image"
        elif kind == b"IDAT":
            data += chunk
        offset += length + 12
    data, stride = zlib.decompress(data), width * 4
    above, result = bytearray(stride), bytearray()
    for y in range(height):
        start = y * (stride + 1)
        kind, row = data[start], bytearray(data[start + 1 : start + 1 + stride])
        for x in range(stride):
            a = row[x - 4] if x >= 4 else 0
            b, c = above[x], above[x - 4] if x >= 4 else 0
            p = a + b - c
            paeth = min((abs(p - a), 0, a), (abs(p - b), 1, b), (abs(p - c), 2, c))[2]
            row[x] = (row[x] + (0, a, b, (a + b) // 2, paeth)[kind]) % 256
        result += row
        above = row
    return result


def argb(size):
    """The small icns images: one channel after another, in literal runs."""
    rgba, result = pixels(png(size)), b"ARGB"
    for channel in (3, 0, 1, 2):
        plane = bytes(rgba[channel::4])
        for start in range(0, len(plane), 128):
            run = plane[start : start + 128]
            result += bytes([len(run) - 1]) + run
    return result


sizes = [16, 24, 32, 48, 64, 256]
images = [png(size) for size in sizes]
offset = 6 + 16 * len(sizes)
header = struct.pack("<HHH", 0, 1, len(sizes))
for size, image in zip(sizes, images):
    header += struct.pack("<BBBBHHII", size % 256, size % 256, 0, 0, 1, 32, len(image), offset)
    offset += len(image)
pathlib.Path("icon.ico").write_bytes(header + b"".join(images))

# Types ic11 to ic14 are the @2x versions of 16, 32, 128 and 256.
entries = [(b"ic04", argb(16)), (b"ic05", argb(32))]
for kind, size in [
    (b"ic07", 128), (b"ic08", 256), (b"ic09", 512), (b"ic10", 1024),
    (b"ic11", 32), (b"ic12", 64), (b"ic13", 256), (b"ic14", 512),
]:
    entries.append((kind, png(size)))
body = b"".join(struct.pack(">4sI", kind, len(data) + 8) + data for kind, data in entries)
pathlib.Path("icon.icns").write_bytes(struct.pack(">4sI", b"icns", len(body) + 8) + body)
PYTHON
