#!/usr/bin/env python3
"""Turn the gallery's cell dumps into PNG pictures.

    scripts/gallery-render.py DIR [--before BEFORE_DIR]

Writes NAME.png beside each NAME.cells in DIR. With --before, also writes
NAME.compare.png: the same scene from BEFORE_DIR on the left, DIR on the
right. Needs Pillow (`python3 -m pip install pillow`) and a monospace font
with box drawing and block elements; set ROOT_CAUSE_FONT to its path if the
usual places don't have one.
"""

import os
import subprocess
import sys
from pathlib import Path

try:
    from PIL import Image, ImageDraw, ImageFont
except ImportError:
    print("gallery-render needs Pillow: python3 -m pip install pillow")
    sys.exit(1)

CELL_W, CELL_H, SIZE = 10, 21, 17
PAD = 12
DEFAULT_FG, DEFAULT_BG = (212, 212, 212), (20, 22, 26)
FONT_PLACES = [
    "/usr/share/fonts/truetype/dejavu/DejaVuSansMono.ttf",
    "/usr/share/fonts/TTF/DejaVuSansMono.ttf",
    "/Library/Fonts/DejaVuSansMono.ttf",
    "/System/Library/Fonts/Menlo.ttc",
    "C:/Windows/Fonts/consola.ttf",
]


def find_font() -> str:
    if os.environ.get("ROOT_CAUSE_FONT"):
        return os.environ["ROOT_CAUSE_FONT"]
    for place in FONT_PLACES:
        if Path(place).exists():
            return place
    try:
        found = subprocess.run(["fc-match", "-f", "%{file}", "monospace"],
                               capture_output=True, text=True, check=False).stdout.strip()
        if found:
            return found
    except OSError:
        pass
    print("No monospace font found; set ROOT_CAUSE_FONT to a .ttf path.")
    sys.exit(1)


def bold_of(path: str) -> str:
    for a, b in (("Mono.ttf", "Mono-Bold.ttf"), ("Regular", "Bold")):
        candidate = path.replace(a, b)
        if candidate != path and Path(candidate).exists():
            return candidate
    return path


def rgb(value: str, default: tuple[int, int, int]) -> tuple[int, int, int]:
    if value == "-":
        return default
    return tuple(int(value[i:i + 2], 16) for i in (1, 3, 5))


def render(cells: Path, font, bold) -> Image.Image:
    rows = []
    width = height = 0
    for line in cells.read_text(encoding="utf-8").splitlines():
        if line.startswith("#"):
            continue
        x, y, fg, bg, b, rev, under, dim, sym = line.split("\t", 8)
        x, y = int(x), int(y)
        width, height = max(width, x + 1), max(height, y + 1)
        rows.append((x, y, fg, bg, b == "1", rev == "1", under == "1", dim == "1", sym))
    img = Image.new("RGB", (width * CELL_W + 2 * PAD, height * CELL_H + 2 * PAD), DEFAULT_BG)
    draw = ImageDraw.Draw(img)
    for x, y, fg, bg, is_bold, rev, under, dim, sym in rows:
        fore, back = rgb(fg, DEFAULT_FG), rgb(bg, DEFAULT_BG)
        if rev:
            fore, back = back, fore
        if dim:
            fore = tuple((f + b) // 2 for f, b in zip(fore, back))
        px, py = PAD + x * CELL_W, PAD + y * CELL_H
        draw.rectangle([px, py, px + CELL_W - 1, py + CELL_H - 1], fill=back)
        # Block elements fill their cell exactly; a font may leave seams.
        if sym == "█":
            draw.rectangle([px, py, px + CELL_W - 1, py + CELL_H - 1], fill=fore)
        elif sym == "▀":
            draw.rectangle([px, py, px + CELL_W - 1, py + CELL_H // 2 - 1], fill=fore)
        elif sym == "▄":
            draw.rectangle([px, py + CELL_H // 2, px + CELL_W - 1, py + CELL_H - 1], fill=fore)
        elif len(sym) == 1 and 0x2800 <= ord(sym) <= 0x28FF:
            # Braille: drawn as dots, since many fonts have none.
            bits = ord(sym) - 0x2800
            order = [(0, 0), (0, 1), (0, 2), (1, 0), (1, 1), (1, 2), (0, 3), (1, 3)]
            for i, (dx, dy) in enumerate(order):
                if bits & (1 << i):
                    cx = px + (CELL_W * (1 + 2 * dx)) // 4
                    cy = py + (CELL_H * (1 + 2 * dy)) // 8
                    draw.rectangle([cx - 1, cy - 1, cx, cy], fill=fore)
        elif sym.strip():
            draw.text((px, py + 1), sym, font=bold if is_bold else font, fill=fore)
        if under:
            draw.line([px, py + CELL_H - 2, px + CELL_W - 1, py + CELL_H - 2], fill=fore)
    return img


def side_by_side(left: Image.Image, right: Image.Image, font) -> Image.Image:
    w = max(left.width, right.width)
    out = Image.new("RGB", (w * 2 + 30, max(left.height, right.height) + 36), (11, 12, 15))
    out.paste(left, (10, 30))
    out.paste(right, (w + 20, 30))
    draw = ImageDraw.Draw(out)
    draw.text((14, 6), "before", font=font, fill=(154, 164, 178))
    draw.text((w + 24, 6), "after", font=font, fill=(255, 214, 102))
    return out


def main() -> int:
    args = sys.argv[1:]
    if not args or args[0] in ("-h", "--help"):
        print(__doc__)
        return 0 if args else 2
    directory = Path(args[0])
    before = Path(args[2]) if len(args) >= 3 and args[1] == "--before" else None
    path = find_font()
    font = ImageFont.truetype(path, SIZE)
    bold = ImageFont.truetype(bold_of(path), SIZE)
    dumps = sorted(directory.glob("*.cells"))
    if not dumps:
        print(f"No .cells files in {directory}; run root-cause-gallery first.")
        return 1
    for cells in dumps:
        img = render(cells, font, bold)
        img.save(cells.with_suffix(".png"))
        if before and (before / cells.name).exists():
            old = render(before / cells.name, font, bold)
            side_by_side(old, img, bold).save(cells.with_suffix(".compare.png"))
        print(cells.with_suffix(".png"))
    return 0


if __name__ == "__main__":
    sys.exit(main())
