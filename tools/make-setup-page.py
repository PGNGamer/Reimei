#!/usr/bin/env python3
"""Builds the Reimei setup page from branding/setup/setup-page.html.

    python3 tools/make-setup-page.py

Embeds the fonts (Inter and Inter Display, SIL Open Font License) so the page
looks the same with no internet, and writes two files:
    system_files/usr/share/nokaze/setup/index.html   the page the OS shows
    branding/setup/preview.html                      the same page for a web preview

Needs Python 3 with fonttools and brotli (pip install fonttools brotli) and the
Inter fonts installed, or their paths in the INTER_DIR environment variable.
"""

import base64
import io
import json
import os
from pathlib import Path

from fontTools import subset
from fontTools.ttLib import TTFont

ROOT = Path(__file__).resolve().parent.parent
SOURCE = ROOT / "branding/setup/setup-page.html"
INTER_DIR = Path(os.environ.get("INTER_DIR", "/usr/share/fonts/opentype/inter"))
FACES = [
    ("Reimei Display", 300, "InterDisplay-Light.otf"),
    ("Reimei Text", 400, "Inter-Regular.otf"),
    ("Reimei Text", 500, "Inter-Medium.otf"),
]
# Basic Latin, Latin-1 and the few punctuation marks the page uses
UNICODES = list(range(0x20, 0x7F)) + list(range(0xA0, 0x100)) + [0x2013, 0x2014, 0x2018, 0x2019, 0x201C, 0x201D, 0x2026, 0xB7]


def font_face(family, weight, filename):
    options = subset.Options()
    options.flavor = "woff2"
    options.layout_features = ["kern", "liga", "calt", "tnum", "case"]
    font = TTFont(INTER_DIR / filename)
    subsetter = subset.Subsetter(options)
    subsetter.populate(unicodes=UNICODES)
    subsetter.subset(font)
    font.flavor = "woff2"
    buffer = io.BytesIO()
    font.save(buffer)
    data = base64.b64encode(buffer.getvalue()).decode()
    return (f'@font-face{{font-family:"{family}";font-weight:{weight};font-style:normal;font-display:swap;'
            f'src:url(data:font/woff2;base64,{data}) format("woff2")}}')


def main():
    fonts = "\n".join(font_face(*face) for face in FACES)
    page = SOURCE.read_text(encoding="utf-8").replace("/*FONTS*/", fonts)
    logo = json.loads((ROOT / "branding/logo-paths.json").read_text())   # written by tools/make-logo.py
    for key, value in (("{{LOGO_VIEWBOX}}", logo["viewBox"]), ("{{LOGO_FULL}}", logo["full"]), ("{{LOGO_MARK}}", logo["mark"])):
        page = page.replace(key, value)

    # one card per wallpaper, with its own small picture (list written by tools/make-branding.py)
    cards = []
    for index, wall in enumerate(json.loads((ROOT / "branding/wallpapers.json").read_text())):
        shot = ROOT / "system_files/usr/share/wallpapers" / wall["id"] / "contents/screenshot.jpg"
        picture = base64.b64encode(shot.read_bytes()).decode()
        cards.append(
            f'          <button class="wall" type="button" data-wall="{wall["id"]}" aria-pressed="{"true" if index == 0 else "false"}">\n'
            f'            <span class="pic" style="background-image:url(data:image/jpeg;base64,{picture})"></span>\n'
            f'            <span class="name">{wall["title"].removeprefix("Reimei ") if index else wall["title"]}</span><span class="sub">{wall["about"]}</span>\n'
            f'            <span class="tick"><svg aria-hidden="true"><use href="#check"/></svg></span>\n'
            f'          </button>')
    page = page.replace("{{WALLS}}", "\n".join(cards))

    preview = ROOT / "branding/setup/preview.html"
    preview.write_text(page, encoding="utf-8")

    # The OS shows the page from a file, so it needs to be a complete document
    head, _, rest = page.partition("<style>")
    document = (
        '<!doctype html>\n<html lang="en">\n<head>\n<meta charset="utf-8">\n'
        '<meta name="viewport" content="width=device-width, initial-scale=1, viewport-fit=cover">\n'
        + head
        + "<style>*,*::before,*::after{box-sizing:border-box}body{margin:0}img{max-width:100%}[hidden]{display:none!important}</style>\n"
        + "<style>" + rest.replace("<svg width=\"0\"", "</head>\n<body>\n<svg width=\"0\"", 1)
        + "\n</body>\n</html>\n"
    )
    target = ROOT / "system_files/usr/share/nokaze/setup/index.html"
    target.parent.mkdir(parents=True, exist_ok=True)
    target.write_text(document, encoding="utf-8")
    print(f"wrote {target} ({target.stat().st_size // 1024} KB) and {preview}")


if __name__ == "__main__":
    main()
