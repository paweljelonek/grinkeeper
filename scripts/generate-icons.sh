#!/bin/sh
# Regenerates the bitmap icons from the SVG sources.
# Needs macOS, python3 and resvg (cargo install resvg).
set -eu
cd "$(dirname "$0")/../assets"
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT

resvg -w 256 icon.svg icon-256.png
resvg -w 64 icon.svg tray-active.png
resvg -w 64 icon-paused.svg tray-paused.png

mkdir "$work/icon.iconset"
for size in 16 32 128 256 512; do
    resvg -w "$size" icon.svg "$work/icon.iconset/icon_${size}x${size}.png"
    resvg -w "$((size * 2))" icon.svg "$work/icon.iconset/icon_${size}x${size}@2x.png"
done
iconutil -c icns -o icon.icns "$work/icon.iconset"

for size in 16 24 32 48 64 256; do
    resvg -w "$size" icon.svg "$work/$size.png"
done
python3 - "$work" <<'PYTHON'
import pathlib, struct, sys

sizes = [16, 24, 32, 48, 64, 256]
images = [pathlib.Path(sys.argv[1], f"{size}.png").read_bytes() for size in sizes]
offset = 6 + 16 * len(sizes)
header = struct.pack("<HHH", 0, 1, len(sizes))
for size, image in zip(sizes, images):
    header += struct.pack("<BBBBHHII", size % 256, size % 256, 0, 0, 1, 32, len(image), offset)
    offset += len(image)
pathlib.Path("icon.ico").write_bytes(header + b"".join(images))
PYTHON
