#!/usr/bin/env python3
"""Draws the Reimei logo and writes it as SVG.

    python3 tools/make-logo.py

The logo is a faceted halo rising over a horizon line. In the full logo the
kanji 黎明 (reimei, daybreak) sit under the halo where the sun would be; the
small mark, used where the kanji would be too small to read, has a plain sun.

Writes branding/reimei-logo.svg (full) and branding/reimei-mark.svg (small mark),
their PNG copies branding/logo.png and branding/mark.png (read by make-branding.py),
and branding/logo-paths.json (read by make-setup-page.py). The Start button's icon
(reimei-start) is the small mark in a square, sharp at every size.
The kanji outlines come from Noto Sans CJK JP Bold (SIL Open Font License).
Needs Python 3 with fonttools and cairosvg, and that font installed (or its path in NOTO_CJK).
"""

import json
import os
from pathlib import Path

import cairosvg
from fontTools.pens.boundsPen import BoundsPen
from fontTools.pens.svgPathPen import SVGPathPen
from fontTools.pens.transformPen import TransformPen
from fontTools.ttLib import TTCollection

ROOT = Path(__file__).resolve().parent.parent
NOTO = Path(os.environ.get("NOTO_CJK", "/usr/share/fonts/opentype/noto/NotoSansCJK-Bold.ttc"))
KANJI = "黎明"

CX, BASE = 256, 300          # centre line and the level the halo stands on
T = 0.41421356               # tan(22.5 degrees): gives the half-octagon its 45-degree facets


def arch(apothem):
    """Upper half of a regular octagon, as points from bottom-left round to bottom-right."""
    a, t = apothem, apothem * T
    return [(CX - a, BASE), (CX - a, BASE - t), (CX - t, BASE - a), (CX + t, BASE - a), (CX + a, BASE - t), (CX + a, BASE)]


def poly(points):
    return "M" + "L".join(f"{round(x)} {round(y)}" for x, y in points) + "Z"


HALO = poly(arch(216) + arch(176)[::-1])                    # ring: outer edge, then back along the inner edge
SUN = poly(arch(112))
HORIZON = poly([(32, 328), (496, 328), (474, 380), (10, 380)])
VIEWBOX = (10, 84, 486, 296)


def kanji_path(box):
    """Outlines of the two kanji, scaled to sit side by side in box = (x0, y0, x1, y1)."""
    font = next(f for f in TTCollection(NOTO).fonts if "JP" in f["name"].getDebugName(4))
    glyphs, cmap = font.getGlyphSet(), font.getBestCmap()
    x0, y0, x1, y1 = box
    gap = 10
    size = min((x1 - x0 - gap) / 2, y1 - y0)
    start = (x0 + x1) / 2 - (2 * size + gap) / 2
    pen = SVGPathPen(glyphs, ntos=lambda n: f"{n:.1f}".rstrip("0").rstrip("."))
    for index, char in enumerate(KANJI):
        glyph = glyphs[cmap[ord(char)]]
        bounds = BoundsPen(glyphs)
        glyph.draw(bounds)
        gx0, gy0, gx1, gy1 = bounds.bounds
        scale = size / max(gx1 - gx0, gy1 - gy0)
        left = start + index * (size + gap) + (size - (gx1 - gx0) * scale) / 2
        # font coordinates have y pointing up; SVG has y pointing down
        glyph.draw(TransformPen(pen, (scale, 0, 0, -scale, left - gx0 * scale, y1 + gy0 * scale)))
    return pen.getCommands()


def svg(path, comment, box=None):
    x, y, w, h = box or VIEWBOX
    return f'''<svg xmlns="http://www.w3.org/2000/svg" viewBox="{x} {y} {w} {h}" width="{w * 2}" height="{h * 2}">
  <!-- {comment} -->
  <defs>
    <linearGradient id="g" x1="{x}" x2="{x + w}" y1="0" y2="0" gradientUnits="userSpaceOnUse">
      <stop offset="0" stop-color="#0778c0"/><stop offset=".5" stop-color="#029fdb"/><stop offset="1" stop-color="#68c8f0"/>
    </linearGradient>
  </defs>
  <path fill="url(#g)" d="{path}"/>
</svg>
'''


if __name__ == "__main__":
    full = HALO + kanji_path((138, 186, 374, 300)) + HORIZON
    mark = HALO + SUN + HORIZON
    (ROOT / "branding/reimei-logo.svg").write_text(svg(full, "Reimei (黎明, daybreak): the kanji under a halo rising over the horizon"), encoding="utf-8")
    (ROOT / "branding/reimei-mark.svg").write_text(svg(mark, "Reimei small mark: a sun and its halo rising over the horizon"), encoding="utf-8")
    x, y, w, h = VIEWBOX
    side = w + 24
    (ROOT / "system_files/usr/share/icons/hicolor/scalable/apps/reimei-start.svg").write_text(
        svg(mark, "Start button: the Reimei small mark", (x - 12, y - (side - h) // 2, side, side)), encoding="utf-8")
    (ROOT / "branding/logo-paths.json").write_text(json.dumps({"viewBox": " ".join(map(str, VIEWBOX)), "full": full, "mark": mark}, indent=1) + "\n")
    for name, png in (("reimei-logo.svg", "logo.png"), ("reimei-mark.svg", "mark.png")):
        cairosvg.svg2png(url=str(ROOT / "branding" / name), write_to=str(ROOT / "branding" / png), output_width=VIEWBOX[2] * 4)
    print("logo written;", len(full), "characters of path data in the full logo")
