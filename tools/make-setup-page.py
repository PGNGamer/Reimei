#!/usr/bin/env python3
"""Builds the Reimei setup page and the installer page from their sources.

    python3 tools/make-setup-page.py

Embeds the system font (Reimei Sans, made by tools/make-font.py) so the pages look
the same on the installer USB, where that font is not installed, and writes, for each page, the full document and a
copy that opens in any web browser:
    branding/setup/setup-page.html      -> system_files/usr/share/reimei/setup/index.html, branding/setup/preview.html
    installer/ui/installer-page.html    -> installer/ui/index.html, installer/ui/preview.html

Needs Python 3 with fonttools and brotli (pip install fonttools brotli).
"""

import base64
import io
import json
from pathlib import Path

from fontTools import subset
from fontTools.ttLib import TTFont

ROOT = Path(__file__).resolve().parent.parent
SOURCE = ROOT / "branding/setup/setup-page.html"
FONT_DIR = ROOT / "system_files/usr/share/fonts/reimei-sans"
FACES = [
    ("Reimei Display", 300, "ReimeiSans-Light.ttf"),
    ("Reimei Text", 400, "ReimeiSans-Regular.ttf"),
    ("Reimei Text", 500, "ReimeiSans-Medium.ttf"),
]
# Basic Latin, Latin-1 and the few punctuation marks the page uses
UNICODES = list(range(0x20, 0x7F)) + list(range(0xA0, 0x100)) + [0x2013, 0x2014, 0x2018, 0x2019, 0x201C, 0x201D, 0x2026, 0xB7]


def font_face(family, weight, filename):
    options = subset.Options()
    options.flavor = "woff2"
    options.layout_features = ["kern"]
    font = TTFont(FONT_DIR / filename)
    subsetter = subset.Subsetter(options)
    subsetter.populate(unicodes=UNICODES)
    subsetter.subset(font)
    font.flavor = "woff2"
    buffer = io.BytesIO()
    font.save(buffer)
    data = base64.b64encode(buffer.getvalue()).decode()
    return (f'@font-face{{font-family:"{family}";font-weight:{weight};font-style:normal;font-display:swap;'
            f'src:url(data:font/woff2;base64,{data}) format("woff2")}}')


def build(source, document, preview):
    """Fill the fonts, logo and pictures into a page source; write the full document and the preview copy."""
    fonts = "\n".join(font_face(*face) for face in FACES)
    page = source.read_text(encoding="utf-8").replace("/*FONTS*/", fonts)
    logo = json.loads((ROOT / "branding/logo-paths.json").read_text())   # written by tools/make-logo.py
    for key, value in (("{{LOGO_VIEWBOX}}", logo["viewBox"]), ("{{LOGO_FULL}}", logo["full"]), ("{{LOGO_MARK}}", logo["mark"])):
        page = page.replace(key, value)

    if "{{WALLS}}" in page:
        # one card per wallpaper, with its own small picture (list written by tools/make-branding.py)
        # after Daybreak, the one that follows the time of day (picture from tools/make-daybreak.py)
        picture = base64.b64encode((ROOT / "branding/setup/daybreak.jpg").read_bytes()).decode()
        cards = [
            '          <button class="wall wide" type="button" data-wall="Daybreak" aria-pressed="true">\n'
            f'            <span class="pic" style="background-image:url(data:image/jpeg;base64,{picture})"></span>\n'
            '            <span class="name">Daybreak</span><span class="sub">The sun rises and sets on your desktop as it does outside</span>\n'
            '            <span class="tick"><svg aria-hidden="true"><use href="#check"/></svg></span>\n'
            '          </button>'
        ]
        for wall in json.loads((ROOT / "branding/wallpapers.json").read_text()):
            shot = ROOT / "system_files/usr/share/wallpapers" / wall["id"] / "contents/screenshot.jpg"
            picture = base64.b64encode(shot.read_bytes()).decode()
            cards.append(
                f'          <button class="wall" type="button" data-wall="{wall["id"]}" aria-pressed="false">\n'
                f'            <span class="pic" style="background-image:url(data:image/jpeg;base64,{picture})"></span>\n'
                f'            <span class="name">{wall["title"].removeprefix("Reimei ")}</span><span class="sub">{wall["about"]}</span>\n'
                f'            <span class="tick"><svg aria-hidden="true"><use href="#check"/></svg></span>\n'
                f'          </button>')
        page = page.replace("{{WALLS}}", "\n".join(cards))

    preview.write_text(page, encoding="utf-8")

    # The OS and the installer show the page from a file, so it needs to be a complete document
    head, _, rest = page.partition("<style>")
    text = (
        '<!doctype html>\n<html lang="en">\n<head>\n<meta charset="utf-8">\n'
        '<meta name="viewport" content="width=device-width, initial-scale=1, viewport-fit=cover">\n'
        + head
        + "<style>*,*::before,*::after{box-sizing:border-box}body{margin:0}img{max-width:100%}[hidden]{display:none!important}</style>\n"
        + "<style>" + rest.replace("<svg width=\"0\"", "</head>\n<body>\n<svg width=\"0\"", 1)
        + "\n</body>\n</html>\n"
    )
    document.parent.mkdir(parents=True, exist_ok=True)
    document.write_text(text, encoding="utf-8")
    print(f"wrote {document} ({document.stat().st_size // 1024} KB) and {preview}")


def main():
    # the first-run setup page the OS shows
    build(ROOT / "branding/setup/setup-page.html",
          ROOT / "system_files/usr/share/reimei/setup/index.html",
          ROOT / "branding/setup/preview.html")
    # the installer's own screens, shown from the installer USB
    build(ROOT / "installer/ui/installer-page.html",
          ROOT / "installer/ui/index.html",
          ROOT / "installer/ui/preview.html")


if __name__ == "__main__":
    main()
