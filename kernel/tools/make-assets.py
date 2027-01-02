#!/usr/bin/env python3
"""Make the picture and font files the kernel and the home screen build in.

  python3 tools/make-assets.py      (needs Pillow and the DejaVu fonts)

font.bin  the kernel's error screen: 95 characters (space to ~), 8x16, one byte per
          row, left pixel = top bit. Rendered from DejaVu Sans Mono Bold. (The system
          font is made by make-font.py.)
logo.bin  the Reimei mark from branding/mark.png: width, height (u32 each), then
          one byte of coverage and three of colour per pixel.
"""
import pathlib, struct
from PIL import Image, ImageDraw, ImageFont

here = pathlib.Path(__file__).resolve().parent.parent
out = here / "sdk" / "assets"
out.mkdir(parents=True, exist_ok=True)

font = ImageFont.truetype("/usr/share/fonts/truetype/dejavu/DejaVuSansMono-Bold.ttf", 13)
data = bytearray()
for code in range(32, 127):
    im = Image.new("L", (8, 16), 0)
    ImageDraw.Draw(im).text((0, 0), chr(code), font=font, fill=255)
    for y in range(16):
        row = 0
        for x in range(8):
            if im.getpixel((x, y)) > 110:
                row |= 0x80 >> x
        data.append(row)
(out / "font.bin").write_bytes(data)

mark = Image.open(here.parent / "branding" / "mark.png").convert("RGBA")
mark = mark.crop(mark.getbbox())
w = 480
mark = mark.resize((w, round(mark.height * w / mark.width)), Image.LANCZOS)
px = bytearray(struct.pack("<II", mark.width, mark.height))
for r, g, b, a in mark.getdata():
    px += bytes((a, r, g, b))
(out / "logo.bin").write_bytes(px)
print("font.bin", len(data), "logo.bin", len(px), mark.size)
