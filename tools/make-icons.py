#!/usr/bin/env python3
"""Draws Reimei's icons for the apps that come with the system.

    python3 tools/make-icons.py             write system_files/usr/share/icons/reimei
    python3 tools/make-icons.py --sheet F   also write one SVG with all of them, to look at

One family with the icons of Reimei Files and the Task Manager: a dark rounded
tile, something simple in the colours of a sunrise, and under it the slanted
horizon bar from the Reimei logo. Programs with a look of their own (Firefox,
Steam, anything installed later) keep it, and everything not drawn here comes
from Breeze.
"""
import shutil
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
OUT = ROOT / "system_files/usr/share/icons/reimei"

INK, TILE = "#070e15", "#12293a"
COLOURS = {  # light and deep end of each gradient
    "blue": ("#3cc0f0", "#0a84c9"), "sky": ("#b5e6fa", "#68c8f0"), "deep": ("#0b6fae", "#064f80"),
    "coral": ("#ffa98a", "#f4694a"), "gold": ("#ffdc92", "#f7a84a"), "violet": ("#b9a4ff", "#7a5cf0"),
    "rose": ("#ff9db8", "#ee4f80"), "mint": ("#9df0d4", "#2fb893"), "paper": ("#f6fbff", "#c7d8e4"),
    "steel": ("#d3e2ec", "#8ba5b8"),
}
BAR = '<path d="M56 194H222L212 220H46Z" fill="url(#brand)"/>'


def g(name):
    return f'url(#{name})'


def icon(what, body, bar=True):
    used = "".join(
        f'<linearGradient id="{name}" x1="0" y1="0" x2="1" y2="1"><stop offset="0" stop-color="{a}"/><stop offset="1" stop-color="{b}"/></linearGradient>'
        for name, (a, b) in COLOURS.items() if f"url(#{name})" in body)
    return (f'<svg xmlns="http://www.w3.org/2000/svg" width="256" height="256" viewBox="0 0 256 256"><!-- {what}. Drawn by tools/make-icons.py -->'
            f'<defs><linearGradient id="tile" x1="0" y1="0" x2="1" y2="1"><stop offset="0" stop-color="{TILE}"/><stop offset="1" stop-color="{INK}"/></linearGradient>'
            '<linearGradient id="brand" x1="0" y1="0" x2="1" y2="0"><stop offset="0" stop-color="#0778c0"/><stop offset=".5" stop-color="#029fdb"/><stop offset="1" stop-color="#68c8f0"/></linearGradient>'
            f'{used}</defs><rect x="12" y="12" width="232" height="232" rx="54" fill="url(#tile)"/>'
            '<rect x="13.5" y="13.5" width="229" height="229" rx="52.5" fill="none" stroke="#68c8f0" stroke-opacity=".28" stroke-width="3"/>'
            f'{body}{BAR if bar else ""}</svg>\n')


def line(d, colour, width, extra=""):
    return f'<path d="{d}" fill="none" stroke="{colour}" stroke-width="{width}" stroke-linecap="round" stroke-linejoin="round" {extra}/>'


def sheet(x, y, w, h, r, fill, extra=""):
    return f'<rect x="{x}" y="{y}" width="{w}" height="{h}" rx="{r}" fill="{fill}" {extra}/>'


def dot(x, y, r, fill, extra=""):
    return f'<circle cx="{x}" cy="{y}" r="{r}" fill="{fill}" {extra}/>'


def sliders():
    out = ""
    for y, x, colour in ((72, 160, "sky"), (116, 92, "gold"), (160, 146, "coral")):
        out += line(f"M56 {y}H200", "#3a566b", 13) + line(f"M56 {y}H{x}", g(colour).replace("url(#sky)", "#68c8f0").replace("url(#gold)", "#f7b45c").replace("url(#coral)", "#f9795a"), 13)
        out += dot(x, y, 19, g(colour)) + dot(x, y, 7, INK)
    return out


def terminal():
    return (sheet(42, 50, 172, 128, 20, "#0a1722") + sheet(43.5, 51.5, 169, 125, 18.5, "none", 'stroke="#68c8f0" stroke-opacity=".35" stroke-width="3"')
            + line("M70 88L100 114L70 140", "#8be9c9", 15) + line("M118 142H170", "#68c8f0", 15))


def shop():
    return (line("M98 88V76a30 30 0 0 1 60 0v12", "#ffd9c9", 11)
            + f'<path d="M62 86h132a8 8 0 0 1 8 7.200l7 78a11 11 0 0 1-11 12H58a11 11 0 0 1-11-12l7-78A8 8 0 0 1 62 86z" fill="{g("coral")}"/>'
            + line("M128 108v44M108 134l20 20 20-20", "#fff6f1", 12))


def note():
    return (sheet(64, 44, 116, 138, 16, g("paper")) + line("M84 76H160M84 102H160M84 128H130", "#7d96a8", 9)
            + f'<path d="M134 158L192 90l22 19-58 68-28 8z" fill="{g("gold")}"/><path d="M134 158l22 19-28 8z" fill="#3a2a1a"/>'
            + '<path d="M192 90l9-10a7 7 0 0 1 10-.6l12 10.500a7 7 0 0 1 .6 10L214 109z" fill="#ff8666"/>')


def code():
    return (sheet(42, 48, 172, 132, 20, g("violet")) + line("M100 86L70 114l30 28M156 86l30 28-30 28", "#ffffff", 13) + line("M138 78L118 150", "#e4dcff", 10))


def capture():
    return (line("M52 92V70a16 16 0 0 1 16-16h22M166 54h22a16 16 0 0 1 16 16v22M204 138v22a16 16 0 0 1-16 16h-22M90 176H68a16 16 0 0 1-16-16v-22", "#b9a4ff", 12)
            + dot(128, 115, 38, g("violet")) + dot(128, 115, 24, "#150f33") + dot(128, 115, 14, g("sky")) + dot(121, 108, 5, "#fff"))


def calculator():
    out = sheet(66, 40, 124, 144, 20, g("steel")) + sheet(80, 54, 96, 34, 8, "#0d1822") + line("M150 62v18", "#68c8f0", 6)
    for row, y in enumerate((106, 134, 162)):
        for column, x in enumerate((92, 128, 164)):
            out += dot(x, y, 10.5, g("coral") if column == 2 else "#2b4254")
    return out


def picture():
    return ('<clipPath id="c"><rect x="44" y="50" width="168" height="130" rx="20"/></clipPath><g clip-path="url(#c)">'
            + sheet(44, 50, 168, 130, 0, g("gold")) + sheet(44, 50, 168, 60, 0, "#ff9a78", 'fill-opacity=".55"') + dot(128, 122, 30, "#fff4dc")
            + '<path d="M44 150l44-38 34 30 38-34 52 44v34H44z" fill="#a4486a"/><path d="M44 168l52-26 40 24 36-18 40 20v20H44z" fill="#3d1f45"/></g>'
            + sheet(45.5, 51.5, 165, 127, 18.5, "none", 'stroke="#fff" stroke-opacity=".35" stroke-width="3"'))


def document():
    return (f'<path d="M80 42h66l42 42v84a16 16 0 0 1-16 16H80a16 16 0 0 1-16-16V58a16 16 0 0 1 16-16z" fill="{g("paper")}"/><path d="M146 42l42 42h-30a12 12 0 0 1-12-12z" fill="#93abbc"/>'
            + sheet(50, 112, 100, 44, 12, g("rose")) + line("M70 134h60", "#fff", 11) + line("M166 112h4M166 134h4M88 84h34", "#9db2c2", 9))


def film():
    return sheet(42, 52, 172, 126, 24, g("rose")) + '<path d="M108 84v62a7 7 0 0 0 10.500 6l52-31a7 7 0 0 0 0-12l-52-31a7 7 0 0 0-10.500 6z" fill="#fff"/>'


def music():
    return (f'<path d="M100 62l84-18a8 8 0 0 1 10 8v92h-18V86l-60 13v62H98V70a8 8 0 0 1 2-8z" fill="{g("violet")}"/>'
            + f'<ellipse cx="92" cy="160" rx="26" ry="20" fill="{g("violet")}"/><ellipse cx="170" cy="145" rx="26" ry="20" fill="{g("violet")}"/>')


def archive():
    return (sheet(46, 54, 164, 126, 18, g("gold")) + sheet(46, 54, 164, 36, 14, "#ffe9bd")
            + "".join(sheet(117 + (11 if i % 2 else 0), 54 + i * 13, 11, 13, 0, "#6b4215") for i in range(6)) + sheet(112, 130, 32, 30, 8, "#6b4215") + sheet(122, 140, 12, 12, 3, "#ffdc92"))


def about():
    return (sheet(42, 48, 172, 112, 16, g("blue")) + sheet(54, 60, 148, 88, 7, "#0a1722") + line("M128 160v20M94 182h68", "#68c8f0", 12)
            + dot(128, 82, 9, "#68c8f0") + line("M128 104v26", "#68c8f0", 14))


def phone():
    return (sheet(76, 40, 84, 144, 20, g("steel")) + sheet(84, 52, 68, 112, 8, "#0d1822") + sheet(108, 169, 20, 6, 3, "#0d1822")
            + line("M176 84a44 44 0 0 1 0 52M192 66a70 70 0 0 1 0 88", "#8be9c9", 10) + sheet(94, 84, 48, 32, 9, g("blue")) + '<path d="M102 110v18l16-14z" fill="#1596d3"/>' + line("M104 142h28", "#4d6679", 8))


def rings():
    def arc(r, a, b, colour):
        import math
        p = [(128 + r * math.cos(math.radians(t)), 114 + r * math.sin(math.radians(t))) for t in (a, b)]
        return f'<path d="M{p[0][0]:.1f} {p[0][1]:.1f}A{r} {r} 0 {1 if b - a > 180 else 0} 1 {p[1][0]:.1f} {p[1][1]:.1f}" fill="none" stroke="{colour}" stroke-width="20"/>'
    return (dot(128, 114, 18, g("sky")) + arc(36, -90, 130, "#f7a84a") + arc(36, 138, 262, "#029fdb") + arc(61, -90, 30, "#f9795a") + arc(61, 35, 120, "#ee4f80") + arc(61, 125, 200, "#7a5cf0") + arc(61, 205, 262, "#2fb893"))


def drive():
    return (sheet(46, 62, 164, 104, 20, g("steel")) + sheet(60, 76, 136, 40, 10, "#0d1822") + sheet(60, 76, 60, 40, 10, g("blue")) + sheet(124, 76, 34, 40, 4, g("gold"))
            + dot(72, 142, 7, "#2fb893") + line("M150 142h40", "#4d6679", 9))


def key():
    return (dot(96, 112, 46, g("gold")) + dot(96, 112, 19, TILE)
            + f'<path d="M138 101h70a6 6 0 0 1 6 6v32a6 6 0 0 1-6 6h-10a6 6 0 0 1-6-6v-14h-14v12a6 6 0 0 1-6 6h-8a6 6 0 0 1-6-6v-12h-20z" fill="{g("gold")}"/>')


def search():
    return dot(114, 102, 52, g("sky")) + dot(114, 102, 36, "#0e3550") + line("M153 142l40 38", "#68c8f0", 22) + line("M92 94a26 26 0 0 1 20-17", "#b5e6fa", 8)


def letters():
    return sheet(46, 48, 78, 62, 14, g("blue")) + sheet(132, 48, 78, 62, 14, g("violet")) + sheet(46, 118, 78, 62, 14, g("coral")) + sheet(132, 118, 78, 62, 14, g("gold")) \
        + line("M72 96l13-34 13 34M77 85h16", "#fff", 7) + line("M158 62h26M171 62v34", "#fff", 7) + line("M72 134h20a10 10 0 0 1 0 20H74M72 134v30", "#fff", 7) + line("M159 166c-6-4-10-9-10-17a22 22 0 0 1 44 0c0 8-4 13-10 17h9M159 166h-9", "#5b360d", 7)


def face():
    return dot(128, 114, 66, g("gold")) + dot(104, 100, 9, "#4a2b0a") + dot(152, 100, 9, "#4a2b0a") + line("M96 130a34 34 0 0 0 64 0", "#4a2b0a", 11)


def menu():
    return "".join(sheet(50 + 56 * c, 50 + 46 * r, 44, 36, 11, g(name)) for (c, r, name) in ((0, 0, "blue"), (1, 0, "coral"), (2, 0, "gold"), (0, 1, "violet"), (1, 1, "mint"), (2, 1, "rose"), (0, 2, "sky"), (1, 2, "steel"), (2, 2, "blue")))


def share():
    return sheet(42, 50, 130, 92, 16, g("blue")) + sheet(53, 61, 108, 70, 7, "#0a1722") + sheet(108, 96, 106, 84, 16, g("mint")) + sheet(119, 107, 84, 62, 7, "#0a1722") + line("M140 139h42M166 123l17 16-17 16", "#9df0d4", 9)


def shield():
    return f'<path d="M128 42l66 22v46c0 38-28 62-66 76-38-14-66-38-66-76V64z" fill="{g("mint")}"/>' + line("M98 112l22 22 40-44", "#083b2f", 15)


def book():
    return (f'<path d="M50 62c28-10 56-8 78 8v108c-22-16-50-18-78-8z" fill="{g("sky")}"/><path d="M206 62c-28-10-56-8-78 8v108c22-16 50-18 78-8z" fill="{g("blue")}"/>'
            + line("M68 90c14-3 28-2 42 4M68 116c14-3 28-2 42 4", "#0b5f92", 8) + line("M188 90c-14-3-28-2-42 4M188 116c-14-3-28-2-42 4", "#d9f3ff", 8))


def folders():
    return (f'<path d="M62 66a12 12 0 0 1 12-12h32a11 11 0 0 1 8 4l10 11h72a12 12 0 0 1 12 12v60a12 12 0 0 1-12 12H74a12 12 0 0 1-12-12z" fill="#7a5cf0"/>'
            f'<path d="M44 92a12 12 0 0 1 12-12h34a11 11 0 0 1 8 4l9 10h76a12 12 0 0 1 12 12v60a14 14 0 0 1-14 14H58a14 14 0 0 1-14-14z" fill="{g("sky")}"/>')


def clip():
    return sheet(62, 54, 132, 128, 18, g("steel")) + sheet(76, 72, 104, 98, 8, g("paper")) + sheet(98, 40, 60, 32, 12, g("blue")) + line("M92 100h72M92 122h72M92 144h44", "#7d96a8", 9)


def log():
    return sheet(50, 48, 156, 132, 18, "#0a1722", 'stroke="#68c8f0" stroke-opacity=".35" stroke-width="3"') + "".join(line(f"M74 {y}h{w}", c, 9) for y, w, c in ((76, 60, "#68c8f0"), (98, 104, "#4d6679"), (120, 84, "#f7a84a"), (142, 50, "#4d6679"), (160, 92, "#4d6679")))


def update():
    return dot(128, 114, 64, g("blue")) + line("M96 106a34 34 0 0 1 62-10M160 122a34 34 0 0 1-62 10", "#fff", 12) + '<path d="M166 74v30h-30zM90 154v-30h30z" fill="#fff"/>'


def bin_(full):
    body = "".join(f'<path d="{d}" fill="{c}"/>' for d, c in (("M84 82l20-30 34 16-8 24z", "#f6fbff"), ("M120 80l34-34 24 26-14 22z", "#ffdc92"), ("M96 86l30-20 26 24z", "#b5e6fa"))) if full else ""
    return (body + f'<path d="M68 88h120l-11 88a12 12 0 0 1-12 10H91a12 12 0 0 1-12-10z" fill="{g("steel")}" fill-opacity=".92"/>'
            + line("M105 110l5 54M128 110v54M151 110l-5 54", "#4d6679", 8) + sheet(58, 76, 140, 16, 8, g("paper")) + ("" if full else line("M108 72v-6a8 8 0 0 1 8-8h24a8 8 0 0 1 8 8v6", "#c7d8e4", 9)))


# A name here also answers for every longer one that begins with it and a hyphen:
# KDE looks for "kate-symbolic" and takes this theme's "kate" before it asks Breeze.
# build_files/build.sh therefore links in the longer names that Breeze has itself
# (the pages of System Settings, symbolic pictures in the tray).
APPS = {
    # what it is: (picture, names programs ask for)
    "System Settings": (sliders(), ["systemsettings", "preferences-system"]),
    "Terminal": (terminal(), ["utilities-terminal", "org.kde.konsole", "konsole"]),
    "App store": (shop(), ["plasmadiscover", "org.kde.discover", "system-software-install"]),
    "Text editor": (note(), ["kwrite", "accessories-text-editor", "org.kde.kwrite"]),
    "Code editor": (code(), ["kate", "org.kde.kate"]),
    "Screenshots": (capture(), ["spectacle", "org.kde.spectacle", "applets-screenshooter"]),
    "Calculator": (calculator(), ["accessories-calculator", "org.kde.kcalc", "kcalc"]),
    "Pictures": (picture(), ["gwenview", "org.kde.gwenview"]),
    "Documents": (document(), ["okular", "org.kde.okular"]),
    "Videos": (film(), ["haruna", "org.kde.haruna"]),
    "Music": (music(), ["elisa", "org.kde.elisa"]),
    "Archives": (archive(), ["ark", "org.kde.ark", "utilities-file-archiver"]),
    "About this PC": (about(), ["hwinfo", "org.kde.kinfocenter", "kinfocenter"]),
    "Phone link": (phone(), ["kdeconnect", "org.kde.kdeconnect.app"]),
    "Disk usage": (rings(), ["filelight", "org.kde.filelight"]),
    "Drives": (drive(), ["partitionmanager", "org.kde.partitionmanager"]),
    "Passwords": (key(), ["kwalletmanager", "kwalletmanager2", "wallet-open"]),
    "Find files": (search(), ["kfind"]),
    "Characters": (letters(), ["accessories-character-map", "kcharselect"]),
    "Emoji": (face(), ["preferences-desktop-emoticons"]),
    "Menu editor": (menu(), ["kmenuedit"]),
    "Share the screen": (share(), ["krfb", "org.kde.krfb"]),
    "Firewall": (shield(), ["firewall-config"]),
    "Help": (book(), ["khelpcenter", "help-browser"]),
    "Dolphin": (folders(), ["system-file-manager", "org.kde.dolphin"]),
    "Clipboard": (clip(), ["klipper"]),
    "System log": (log(), ["utilities-log-viewer", "org.kde.kjournaldbrowser"]),
    "Updates": (update(), ["system-software-update"]),
}
PLACES = {
    # the dock asks for the "symbolic" ones and is to show these
    "Trash, empty": (bin_(False), ["user-trash", "user-trash-symbolic"]),
    "Trash, with something in it": (bin_(True), ["user-trash-full", "user-trash-full-symbolic"]),
}


def main():
    if OUT.exists():
        shutil.rmtree(OUT)
    drawn = []
    for folder, icons in (("apps", APPS), ("places", PLACES)):
        (OUT / "scalable" / folder).mkdir(parents=True)
        for what, (body, names) in icons.items():
            text = icon(what, body)
            drawn.append(text)
            (OUT / "scalable" / folder / f"{names[0]}.svg").write_text(text)
            for name in names[1:]:
                (OUT / "scalable" / folder / f"{name}.svg").symlink_to(f"{names[0]}.svg")
    (OUT / "index.theme").write_text(
        "[Icon Theme]\nName=Reimei\nComment=Dark tiles on the horizon\nInherits=breeze-dark,breeze,hicolor\nExample=systemsettings\n"
        "FollowsColorScheme=true\nDisplayDepth=32\nDirectories=scalable/apps,scalable/places\n\n"
        + "\n".join(f"[scalable/{folder}]\nSize=64\nMinSize=16\nMaxSize=512\nType=Scalable\nContext={context}\n" for folder, context in (("apps", "Applications"), ("places", "Places"))))
    print(f"{len(drawn)} icons in {OUT.relative_to(ROOT)}")
    if "--sheet" in sys.argv:
        across = 8
        rows = -(-len(drawn) // across)
        cells = "".join(f'<svg x="{20 + i % across * 150}" y="{20 + i // across * 150}" width="130" height="130" viewBox="0 0 256 256">'
                        + text.split("-->", 1)[1].rsplit("</svg>", 1)[0].replace('id="', f'id="i{i}').replace("url(#", f"url(#i{i}") + "</svg>" for i, text in enumerate(drawn))
        Path(sys.argv[sys.argv.index("--sheet") + 1]).write_text(f'<svg xmlns="http://www.w3.org/2000/svg" width="{across * 150 + 20}" height="{rows * 150 + 20}"><rect width="100%" height="100%" fill="#5b7f96"/>{cells}</svg>')


if __name__ == "__main__":
    main()
