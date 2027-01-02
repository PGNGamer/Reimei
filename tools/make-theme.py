#!/usr/bin/env python3
"""Draws Reimei's panel style: the glass of the dock, the tray, menus and
pop-ups, and the marks under running apps. Output:
system_files/usr/share/plasma/desktoptheme/reimei.

Plasma builds every panel from nine pieces (four corners, four sides and a
middle), found by name in an SVG file. Change the numbers below, run this, and
commit the result:

    python3 tools/make-theme.py

Anything this style does not draw comes from Plasma's own default style.
"""
import json
import pathlib
import shutil

ROOT = pathlib.Path(__file__).resolve().parent.parent
OUT = ROOT / "system_files/usr/share/plasma/desktoptheme/reimei"
SCHEME = ROOT / "system_files/usr/share/color-schemes/Reimei.colors"

# The logo's blues, and the glass between night and daybreak
DEEP, BLUE, LIGHT = "#0778c0", "#029fdb", "#68c8f0"
SKY = "#bfe6fa"
DAWN = "#ff8666"
GLASS_TOP, GLASS = "#2b3f52", "#101b27"

# id suffix -> (column, row) in the nine-piece grid
PIECES = {
    "topleft": (0, 0), "top": (1, 0), "topright": (2, 0),
    "left": (0, 1), "center": (1, 1), "right": (2, 1),
    "bottomleft": (0, 2), "bottom": (1, 2), "bottomright": (2, 2),
}
serial = 0


def unique(stem):
    global serial
    serial += 1
    return f"{stem}{serial}"


def gradient(stops, x1=0, y1=0, x2=0, y2=1, box=None):
    """A linear gradient in the piece's own box, or in drawing units if box is given."""
    name = unique("g")
    units = 'gradientUnits="userSpaceOnUse" ' if box else ""
    if box:
        x1, y1, x2, y2 = box
    body = "".join(f'<stop offset="{o}" stop-color="{c}" stop-opacity="{a}"/>' for o, c, a in stops)
    return name, f'<linearGradient id="{name}" {units}x1="{x1}" y1="{y1}" x2="{x2}" y2="{y2}">{body}</linearGradient>'


class Drawing:
    """Lays frames out one below another and collects their pieces."""

    def __init__(self):
        self.defs, self.body, self.y, self.width = [], [], 0, 0

    def paint(self, stops, **where):
        name, text = gradient(stops, **where)
        self.defs.append(text)
        return f"url(#{name})"

    def frame(self, prefix, corner, piece, middle=24):
        """corner is (left, top, right, bottom); piece(name, x, y, w, h) gives the SVG of one piece."""
        left, top, right, bottom = corner
        xs, ws = (0, left, left + middle), (left, middle, right)
        ys, hs = (0, top, top + middle), (top, middle, bottom)
        for name, (column, row) in PIECES.items():
            x, y, w, h = xs[column], self.y + ys[row], ws[column], hs[row]
            if w and h:
                # an invisible rectangle gives the piece its exact size
                self.body.append(f'<g id="{prefix}{name}"><rect x="{x}" y="{y}" width="{w}" height="{h}" fill="#000" fill-opacity="0"/>{piece(name, x, y, w, h)}</g>')
        self.y += top + middle + bottom + 8
        self.width = max(self.width, left + middle + right)

    def hint(self, name, width, height):
        self.body.append(f'<rect id="{name}" x="0" y="{self.y}" width="{width}" height="{height}" fill="#f0f" fill-opacity="0"/>')
        self.y += height + 4

    def margins(self, prefix, top, right, bottom, left, kind="margin"):
        for side, size in (("top", top), ("bottom", bottom)):
            self.hint(f"{prefix}hint-{side}-{kind}", 8, size)
        for side, size in (("left", left), ("right", right)):
            self.hint(f"{prefix}hint-{side}-{kind}", size, 8)

    def save(self, path):
        path.parent.mkdir(parents=True, exist_ok=True)
        size = f'width="{self.width + 4}" height="{self.y}" viewBox="0 0 {self.width + 4} {self.y}"'
        path.write_text(
            f'<svg xmlns="http://www.w3.org/2000/svg" {size}>\n<!-- Written by tools/make-theme.py -->\n<defs>{"".join(self.defs)}</defs>\n'
            + "\n".join(self.body) + "\n</svg>\n")


def quarter(name, x, y, r, inset=0.0):
    """The filled quarter circle of a corner piece of size r, drawn `inset` pixels smaller."""
    q = r - inset
    cx = x + (r if "left" in name else 0)
    cy = y + (r if "top" in name else 0)
    dx = -q if "left" in name else q
    dy = -q if "top" in name else q
    sweep = 1 if name in ("topleft", "bottomright") else 0
    return f"M{cx} {cy}L{cx + dx} {cy}A{q} {q} 0 0 {sweep} {cx} {cy + dy}Z"


def ring(name, x, y, r, line):
    """A hairline along the round edge of a corner piece."""
    cx = x + (r if "left" in name else 0)
    cy = y + (r if "top" in name else 0)
    sx = -1 if "left" in name else 1
    sy = -1 if "top" in name else 1
    sweep = 1 if name in ("topleft", "bottomright") else 0
    q = r - line
    return (f"M{cx + sx * r} {cy}A{r} {r} 0 0 {sweep} {cx} {cy + sy * r}L{cx} {cy + sy * q}"
            f"A{q} {q} 0 0 {1 - sweep} {cx + sx * q} {cy}Z")


def glass(drawing, prefix, r, alpha, edge=1.0, lift=1.0):
    """Dark glass: a little lighter towards the top, with light caught along the rim."""
    def piece(name, x, y, w, h):
        top, bottom = name.startswith("top"), name.startswith("bottom")
        if top:
            fill = drawing.paint([(0, GLASS_TOP, alpha * lift), (1, GLASS, alpha)], box=(0, y, 0, y + h))
            rim = drawing.paint([(0, SKY, .34 * edge), (1, SKY, .15 * edge)], box=(0, y, 0, y + h))
        elif bottom:
            fill = GLASS
            rim = drawing.paint([(0, SKY, .15 * edge), (1, SKY, .09 * edge)], box=(0, y, 0, y + h))
        else:
            fill, rim = GLASS, SKY
        solid = f'fill="{fill}"' + ("" if top else f' fill-opacity="{alpha}"')
        side = f'fill="{rim}"' + ("" if top or bottom else f' fill-opacity="{.15 * edge}"')
        if name in ("topleft", "topright", "bottomleft", "bottomright"):
            return f'<path {solid} d="{quarter(name, x, y, r)}"/><path {side} d="{ring(name, x, y, r, 1)}"/>'
        out = f'<rect {solid} x="{x}" y="{y}" width="{w}" height="{h}"/>'
        line = {"top": (x, y, w, 1), "bottom": (x, y + h - 1, w, 1), "left": (x, y, 1, h), "right": (x + w - 1, y, 1, h)}.get(name)
        if line:
            strength = {"top": .34, "bottom": .09}.get(name, .15) * edge
            out += f'<rect fill="{SKY}" fill-opacity="{strength}" x="{line[0]}" y="{line[1]}" width="{line[2]}" height="{line[3]}"/>'
        return out
    drawing.frame(prefix, (r, r, r, r), piece)


def mask(drawing, r):
    """The outline of the glass, which tells the window manager where to blur."""
    def piece(name, x, y, w, h):
        if name in ("topleft", "topright", "bottomleft", "bottomright"):
            return f'<path fill="#000" d="{quarter(name, x, y, r)}"/>'
        return f'<rect fill="#000" x="{x}" y="{y}" width="{w}" height="{h}"/>'
    drawing.frame("mask-", (r, r, r, r), piece)


def falloff(strength, start=0.0):
    """Shadow strength from the edge of the glass outwards; soft, and zero at the end."""
    steps = 10
    return [(round(start + (1 - start) * i / steps, 4), "#000", round(strength * (1 - i / steps) ** 2.4, 4)) for i in range(steps + 1)]


def shadow(drawing, r, reach, strength):
    """A soft shadow. Each corner piece also covers the rounded corner of the glass."""
    size = reach + r

    def piece(name, x, y, w, h):
        if name == "center":
            return ""
        if name in ("topleft", "topright", "bottomleft", "bottomright"):
            cx = x + (w if "left" in name else 0)
            cy = y + (h if "top" in name else 0)
            shade = unique("s")
            inner = r / size
            stops = [(0, "#000", 0), (round(inner - .0001, 4), "#000", 0)] + falloff(strength, inner)
            drawing.defs.append(f'<radialGradient id="{shade}" gradientUnits="userSpaceOnUse" cx="{cx}" cy="{cy}" r="{size}">'
                                + "".join(f'<stop offset="{o}" stop-color="{c}" stop-opacity="{a}"/>' for o, c, a in stops) + "</radialGradient>")
            return f'<rect fill="url(#{shade})" x="{x}" y="{y}" width="{w}" height="{h}"/>'
        box = {"top": (0, y + reach, 0, y), "bottom": (0, y + r, 0, y + h), "left": (x + reach, 0, x, 0), "right": (x + r, 0, x + w, 0)}[name]
        area = {"top": (x, y, w, reach), "bottom": (x, y + r, w, reach), "left": (x, y, reach, h), "right": (x + r, y, reach, h)}[name]
        fill = drawing.paint(falloff(strength), box=box)
        return f'<rect fill="{fill}" x="{area[0]}" y="{area[1]}" width="{area[2]}" height="{area[3]}"/>'
    drawing.frame("shadow-", (size, size, size, size), piece, middle=8)
    drawing.margins("shadow-", reach, reach, reach, reach)


def surface(path, r, alpha, margin, reach, strength, thick=None):
    drawing = Drawing()
    glass(drawing, "", r, alpha)
    mask(drawing, r)
    shadow(drawing, r, reach, strength)
    drawing.margins("", margin, margin, margin, margin)
    if thick is not None:
        drawing.margins("thick-", thick, thick, thick, thick)
        drawing.body.append(f'<rect id="thick-center" x="0" y="{drawing.y}" width="8" height="8" fill="{GLASS}"/>')
        drawing.y += 12
    drawing.save(OUT / path)


def tasks():
    """Apps in the dock. A running app stands on a piece of the slanted horizon bar
    from the logo; the app in use has the glow of a sunrise behind it."""
    drawing = Drawing()
    left, top, right, bottom = 17, 12, 17, 12

    def state(prefix, plate=None, glow=None, bar=None, bar_width=1.0):
        def piece(name, x, y, w, h):
            out = ""
            row = PIECES[name][1]
            heights = (top, 24, bottom)
            above = (0, top, top + 24)[row]
            total = sum(heights)

            def area(fill):
                corner = name in ("topleft", "topright", "bottomleft", "bottomright")
                if corner:
                    # a 12 pixel round corner in a piece that is wider than that
                    r = 12
                    cx = x if "left" in name else x + w - r
                    rest = x + r if "left" in name else x
                    return (f'<path {fill} d="{quarter(name, cx, y, r)}"/>'
                            f'<rect {fill} x="{rest}" y="{y}" width="{w - r}" height="{h}"/>')
                return f'<rect {fill} x="{x}" y="{y}" width="{w}" height="{h}"/>'
            if plate:
                out += area(f'fill="{plate[0]}" fill-opacity="{plate[1]}"')
            if glow:
                start = y - above
                fill = drawing.paint([(0, glow[0], 0), (.3, glow[0], glow[1] * .10), (.75, glow[0], glow[1] * .55), (1, glow[0], glow[1])], box=(0, start, 0, start + total))
                out += area(f'fill="{fill}"')
            if bar and name == "bottom":
                slant, thick = 1.6, 3
                inset = w * (1 - bar_width) / 2
                x0, x1, y0 = x + inset, x + w - inset, y + h - thick - 2
                fill = bar if bar.startswith("#") else drawing.paint([(0, DEEP, 1), (.5, BLUE, 1), (1, LIGHT, 1)], x1=0, y1=0, x2=1, y2=0)
                out += f'<path fill="{fill}" d="M{x0 + slant} {y0}L{x1} {y0}L{x1 - slant} {y0 + thick}L{x0} {y0 + thick}Z"/>'
            return out
        drawing.frame(prefix, (left, top, right, bottom), piece, middle=22)

    state("normal-", bar="#8fa9bd", bar_width=.5)
    state("normal-hover-", plate=("#dff2fc", .09), bar="#b9d3e4", bar_width=.62)
    state("minimized-", bar="#5f7486", bar_width=.3)
    state("minimized-hover-", plate=("#dff2fc", .07), bar="#8fa9bd", bar_width=.5)
    state("focus-", glow=(BLUE, .50), bar="brand")
    state("focus-hover-", plate=("#dff2fc", .07), glow=(BLUE, .60), bar="brand")
    state("launcher-hover-", plate=("#dff2fc", .09))
    state("hover-", plate=("#dff2fc", .09))
    state("attention-", glow=(DAWN, .55), bar=DAWN)
    state("attention-hover-", plate=("#dff2fc", .07), glow=(DAWN, .65), bar=DAWN)
    state("progress-", plate=(BLUE, .34))
    drawing.margins("normal-", 3, 4, 5, 4)
    drawing.hint("hint-stretch-borders", 4, 4)   # one bar per app, not a row of short ones
    for name, shape in (("bottom", "M2 6L6 2L10 6"), ("top", "M2 2L6 6L10 2"), ("left", "M2 2L6 6L2 10"), ("right", "M6 2L2 6L6 10")):
        drawing.body.append(f'<g id="group-expander-{name}"><rect x="0" y="{drawing.y}" width="12" height="12" fill="#000" fill-opacity="0"/>'
                            f'<path transform="translate(0 {drawing.y})" d="{shape}" fill="none" stroke="{SKY}" stroke-opacity=".0"/></g>')
        drawing.y += 16
    drawing.save(OUT / "widgets/tasks.svg")


def plates():
    """Highlights in lists and menus: a rounded plate in the accent colour."""
    def flat(drawing, prefix, r, fill, alpha, line=0.0):
        def piece(name, x, y, w, h):
            if name in ("topleft", "topright", "bottomleft", "bottomright"):
                out = f'<path fill="{fill}" fill-opacity="{alpha}" d="{quarter(name, x, y, r)}"/>'
                return out + (f'<path fill="{SKY}" fill-opacity="{line}" d="{ring(name, x, y, r, 1)}"/>' if line else "")
            out = f'<rect fill="{fill}" fill-opacity="{alpha}" x="{x}" y="{y}" width="{w}" height="{h}"/>'
            rim = {"top": (x, y, w, 1), "bottom": (x, y + h - 1, w, 1), "left": (x, y, 1, h), "right": (x + w - 1, y, 1, h)}.get(name)
            if line and rim:
                out += f'<rect fill="{SKY}" fill-opacity="{line}" x="{rim[0]}" y="{rim[1]}" width="{rim[2]}" height="{rim[3]}"/>'
            return out
        drawing.frame(prefix, (r, r, r, r), piece)

    view = Drawing()
    flat(view, "normal-", 9, "#dff2fc", 0)
    flat(view, "hover-", 9, "#dff2fc", .10)
    flat(view, "selected-", 9, BLUE, .38, .12)
    flat(view, "selected+hover-", 9, BLUE, .48, .16)
    view.save(OUT / "widgets/viewitem.svg")

    rows = Drawing()
    flat(rows, "normal-", 9, "#dff2fc", 0)
    flat(rows, "hover-", 9, "#dff2fc", .10)
    flat(rows, "pressed-", 9, BLUE, .42, .12)
    flat(rows, "section-", 9, "#dff2fc", .05)
    for prefix in ("normal-", "pressed-", "section-"):
        rows.margins(prefix, 5, 6, 5, 6)
    rows.save(OUT / "widgets/listitem.svg")


def heading():
    """Top and bottom strips of pop-ups: no box, only a hairline."""
    drawing = Drawing()

    def strip(line_at):
        def piece(name, x, y, w, h):
            row = PIECES[name][1]
            if line_at == "bottom" and row == 2:
                return f'<rect fill="{SKY}" fill-opacity=".10" x="{x}" y="{y + h - 1}" width="{w}" height="1"/>'
            if line_at == "top" and row == 0:
                return f'<rect fill="{SKY}" fill-opacity=".10" x="{x}" y="{y}" width="{w}" height="1"/>'
            return ""
        return piece
    drawing.frame("header-", (6, 6, 6, 6), strip("bottom"))
    drawing.frame("footer-", (6, 6, 6, 6), strip("top"))
    drawing.hint("hint-stretch-borders", 4, 4)
    drawing.margins("", 6, 6, 6, 6)
    drawing.save(OUT / "widgets/plasmoidheading.svg")


def main():
    if OUT.exists():
        shutil.rmtree(OUT)
    # see-through where the window manager blurs what is behind, nearly solid
    # where it cannot, solid where a program asks for that
    for folder, alpha in (("translucent/", .62), ("", .94), ("solid/", 1), ("opaque/", 1)):
        surface(folder + "widgets/panel-background.svg", 20, alpha, 4, 26, .34, thick=6)
        surface(folder + "dialogs/background.svg", 18, min(1, alpha + .08), 8, 40, .42)
        surface(folder + "widgets/tooltip.svg", 14, min(1, alpha + .12), 8, 24, .34)
    tasks()
    plates()
    heading()

    # Text and highlights on the glass: Reimei's colours, whatever scheme the programs use
    (OUT / "colors").write_text(SCHEME.read_text())
    (OUT / "plasmarc").write_text(
        "[Wallpaper]\ndefaultWallpaperTheme=Reimei\ndefaultFileSuffix=.jpg\ndefaultWidth=3840\ndefaultHeight=2160\n\n"
        "[ContrastEffect]\nenabled=true\ncontrast=0.9\nintensity=0.62\nsaturation=1.7\n\n"
        "[AdaptiveTransparency]\nenabled=false\n")
    (OUT / "metadata.json").write_text(json.dumps({
        "KPlugin": {
            "Authors": [{"Name": "Kuraboshi"}],
            "Description": "Dark glass with the logo's horizon under the app in use",
            "EnabledByDefault": True,
            "Id": "reimei",
            "License": "Apache-2.0",
            "Name": "Reimei",
            "Version": "1.0",
        },
        "X-Plasma-API": "5.0",
    }, indent=4) + "\n")
    print(f"{sum(1 for p in OUT.rglob('*') if p.is_file())} files in {OUT.relative_to(ROOT)}")


if __name__ == "__main__":
    main()
