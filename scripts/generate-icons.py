"""Regenerate native icons on macOS with: uv run scripts/generate-icons.py"""
# /// script
# dependencies = ["pillow", "resvg-py"]
# ///
from io import BytesIO
from pathlib import Path
import struct
import subprocess
import tempfile
import xml.etree.ElementTree as ET

from PIL import Image
import resvg_py

ROOT = Path(__file__).resolve().parents[1]
OUT = ROOT / "packaging"
SVG = (ROOT / "resources/inkwave.svg").read_text()
GLYPH = ET.fromstring(SVG).find("{http://www.w3.org/2000/svg}path").attrib["d"]


def render(svg, size):
    data = resvg_py.svg_to_bytes(svg_string=svg, width=size, height=size)
    return Image.open(BytesIO(bytes(data))).convert("RGBA")


def launcher(size):
    # Leave the same optical inset as the other icons in the Dock.
    edge = round(size * .82)
    icon = Image.new("RGBA", (size, size))
    icon.paste(render(SVG, edge), ((size - edge) // 2,) * 2)
    return icon


def template(size, outline=False):
    # A light keyline keeps the portable tray glyph visible on dark taskbars.
    stroke = 'stroke="#e8fff2" stroke-width="17" paint-order="stroke" stroke-linejoin="round"' if outline else ""
    return render(f'<svg xmlns="http://www.w3.org/2000/svg" viewBox="76 62 266 282">'
                  f'<path d="{GLYPH}" fill="#102625" fill-rule="evenodd" {stroke}/></svg>', size)


def windows_icon():
    # Classic DIB frames work in NSIS. A compressed 256px frame serves Explorer.
    frames = []
    for size in (16, 24, 32, 48, 256):
        image = launcher(size)
        if size == 256:
            png = BytesIO()
            image.save(png, "PNG", optimize=True)
            data = png.getvalue()
        else:
            # ICO stores two bottom-up bitmaps: BGRA pixels and a padded 1-bit transparency mask.
            pixels = image.tobytes("raw", "BGRA", 0, -1)
            transparent = image.getchannel("A").point(lambda a: 255 if a == 0 else 0).convert("1")
            mask_stride = ((size + 31) // 32) * 4
            mask = transparent.tobytes("raw", "1", mask_stride, -1)
            header = struct.pack("<IiiHHIIiiII", 40, size, size * 2, 1, 32, 0, len(pixels), 0, 0, 0, 0)
            data = header + pixels + mask
        frames.append((size, data))
    directory = bytearray(struct.pack("<HHH", 0, 1, len(frames)))
    offset = 6 + 16 * len(frames)
    for size, data in frames:
        directory.extend(struct.pack("<BBBBHHII", size % 256, size % 256, 0, 0, 1, 32, len(data), offset))
        offset += len(data)
    (OUT / "windows/bolo.ico").write_bytes(directory + b"".join(data for _, data in frames))


if __name__ == "__main__":
    launcher(128).save(OUT / "bolo.png", optimize=True)
    (OUT / "bolo-32.rgba").write_bytes(launcher(32).tobytes())
    (OUT / "tray-32.rgba").write_bytes(template(32, outline=True).tobytes())
    template(54).save(OUT / "menu-template.png", optimize=True)
    windows_icon()
    with tempfile.TemporaryDirectory() as tmp:
        iconset = Path(tmp) / "AppIcon.iconset"
        iconset.mkdir()
        for points in (16, 32, 128, 256, 512):
            for scale in (1, 2):
                suffix = "@2x" if scale == 2 else ""
                launcher(points * scale).save(iconset / f"icon_{points}x{points}{suffix}.png", optimize=True)
        subprocess.run(["iconutil", "-c", "icns", iconset, "-o", OUT / "AppIcon.icns"], check=True)
