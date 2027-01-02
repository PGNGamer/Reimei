#!/usr/bin/env python3
"""Builds every Reimei image asset from the logo.

Run from the repository root, after tools/make-logo.py if the logo changed:

    python3 tools/make-branding.py

Reads branding/logo.png (the full logo, with the kanji) and branding/mark.png
(the small mark, used at sizes where the kanji could not be read).

Needs Python 3 with Pillow and NumPy (pip install pillow numpy).
It rewrites, under system_files/usr/share/:
    plymouth/themes/reimei/watermark.png   the boot logo
    plymouth/themes/spinner/watermark.png  small logo for the fallback boot theme
    icons/hicolor/<size>/apps/reimei-logo.png   app-menu button and About page
    pixmaps/reimei-logo.png
    wallpapers/Reimei*/                    six wallpapers (list in branding/wallpapers.json)
and, for the installer, installer/pixmaps/ (sidebar and top bar pictures).
    color-schemes/Reimei.colors
"""

import json
from pathlib import Path

import numpy as np
from PIL import Image, ImageFilter

ROOT = Path(__file__).resolve().parent.parent
SHARE = ROOT / "system_files/usr/share"
LOGO = Image.open(ROOT / "branding/logo.png").convert("RGBA")
MARK = Image.open(ROOT / "branding/mark.png").convert("RGBA")

# Colours sampled from the logo's left edge, middle and right edge
DEEP, MID, LIGHT = (7, 120, 192), (2, 159, 219), (104, 200, 240)
BOOT_LOGO_HEIGHT = 190  # pixels; Plymouth does not scale images


def fit(height, image=None):
    image = image or LOGO
    width = round(image.width * height / image.height)
    return image.resize((width, height), Image.LANCZOS)


def save(image, path, **kwargs):
    path.parent.mkdir(parents=True, exist_ok=True)
    image.save(path, **kwargs)


def logos():
    save(fit(BOOT_LOGO_HEIGHT), SHARE / "plymouth/themes/reimei/watermark.png", optimize=True)
    save(fit(48, MARK), SHARE / "plymouth/themes/spinner/watermark.png", optimize=True)
    for size in (16, 22, 24, 32, 48, 64, 128, 256, 512):
        canvas = Image.new("RGBA", (size, size), (0, 0, 0, 0))
        inner = max(1, round(size * 0.9))
        logo = (MARK if size <= 64 else LOGO).copy()
        logo.thumbnail((inner, inner), Image.LANCZOS)
        canvas.paste(logo, ((size - logo.width) // 2, (size - logo.height) // 2), logo)
        save(canvas, SHARE / f"icons/hicolor/{size}x{size}/apps/reimei-logo.png", optimize=True)
        if size == 256:
            save(canvas, SHARE / "pixmaps/reimei-logo.png", optimize=True)


def backdrop(width, height, seed):
    """Near-black blue background with a soft diagonal sweep of light in the logo's colours."""
    y, x = np.mgrid[0:height, 0:width].astype(np.float32)
    u, v = x / width, y / height
    base = np.array([5, 8, 13], np.float32) + np.array([7, 12, 20], np.float32) * (1 - v)[..., None]

    # distance from a diagonal line running bottom-left to top-right
    d = (u * 0.55 + v * 0.85) - 0.78
    sweep = np.exp(-(d / 0.20) ** 2) * 0.42 + np.exp(-(d / 0.035) ** 2) * 0.30
    along = np.clip(u * 1.1 - 0.05, 0, 1)[..., None]  # deep blue on the left, light blue on the right
    colour = np.array(DEEP, np.float32) * (1 - along) + np.array(LIGHT, np.float32) * along
    image = base + colour * sweep[..., None]

    # vignette, then a little noise so the smooth gradient does not show bands
    image *= (1 - 0.35 * ((u - 0.5) ** 2 + (v - 0.5) ** 2) * 2)[..., None]
    image += np.random.default_rng(seed).normal(0, 1.2, image.shape).astype(np.float32)
    return Image.fromarray(np.clip(image, 0, 255).astype(np.uint8), "RGB")


def grid(width, height):
    y, x = np.mgrid[0:height, 0:width].astype(np.float32)
    return x / width, y / height


def finish(image, seed, vignette=0.35):
    """Darken the corners, add a little noise against banding, and convert to a picture."""
    height, width = image.shape[:2]
    u, v = grid(width, height)
    image = image * (1 - vignette * ((u - 0.5) ** 2 + (v - 0.5) ** 2) * 2)[..., None]
    image += np.random.default_rng(seed).normal(0, 1.2, image.shape).astype(np.float32)
    return Image.fromarray(np.clip(image, 0, 255).astype(np.uint8), "RGB")


def waves(x, rng, count, low, high):
    """A smooth random curve: a few sine waves of different lengths added together."""
    total = np.zeros_like(x)
    for _ in range(count):
        frequency = rng.uniform(low, high)
        total += np.sin(x * frequency * 6.283 + rng.uniform(0, 6.283)) / frequency
    return total


def dawn(width, height, seed):
    """First light on a still horizon: the sun just below the line, its glow mirrored in water."""
    u, v = grid(width, height)
    horizon = 0.66
    sky = np.clip((horizon - v) / horizon, 0, 1)                      # 1 at the top, 0 at the horizon
    image = (np.array([4, 7, 13], np.float32) * sky[..., None]
             + np.array([10, 44, 82], np.float32) * (1 - sky)[..., None] * (v < horizon)[..., None])
    band = np.exp(-((v - horizon) / 0.085) ** 2)                      # light lying along the horizon
    spread = np.exp(-((u - 0.5) / 0.42) ** 2)
    image += np.array(MID, np.float32) * (band * spread * 0.75)[..., None]
    r2 = ((u - 0.5) * width / height) ** 2 + (v - horizon) ** 2       # the sun's own glow
    image += np.array(LIGHT, np.float32) * (np.exp(-r2 / 0.012) * 0.9)[..., None]
    image += np.array([235, 248, 255], np.float32) * (np.exp(-r2 / 0.0011) * 0.8)[..., None]
    below = v > horizon                                               # water: darker, with ripples
    depth = np.clip((v - horizon) / (1 - horizon), 0, 1)
    ripple = 0.55 + 0.45 * np.sin((depth ** 0.6) * 260 + np.sin(u * 40) * 0.6)
    column = np.exp(-((u - 0.5) / (0.035 + depth * 0.12)) ** 2)
    water = np.array([3, 8, 15], np.float32) + np.array(LIGHT, np.float32) * (column * ripple * (1 - depth) ** 1.5 * 0.55)[..., None]
    water += np.array(DEEP, np.float32) * (np.exp(-depth / 0.25) * spread * 0.35)[..., None]
    image = np.where(below[..., None], water, image)
    return finish(image, seed)


def ridge(width, height, seed):
    """Mountain ridgelines stepping back into morning haze."""
    rng = np.random.default_rng(seed)
    u, v = grid(width, height)
    image = (np.array([5, 9, 16], np.float32) * (1 - v)[..., None] + np.array([16, 70, 120], np.float32) * (v ** 1.6)[..., None])
    image += np.array(LIGHT, np.float32) * (np.exp(-((v - 0.52) / 0.16) ** 2) * np.exp(-((u - 0.62) / 0.5) ** 2) * 0.55)[..., None]
    x = np.linspace(0, 1, width, dtype=np.float32)
    layers = 5
    for layer in range(layers):
        nearness = layer / (layers - 1)                                # 0 = far, 1 = near
        line = 0.50 + nearness * 0.30 + waves(x, rng, 6, 0.6 + nearness, 5 + nearness * 6) * (0.035 + nearness * 0.03)
        colour = np.array([14, 62, 104], np.float32) * (1 - nearness) + np.array([3, 6, 11], np.float32) * nearness
        inside = v > line[None, :]
        haze = np.clip((v - line[None, :]) / 0.18, 0, 1)[..., None]    # each ridge fades into mist at its foot
        layer_colour = colour * (0.75 + 0.25 * haze) + np.array(DEEP, np.float32) * (1 - haze) * 0.18 * (1 - nearness)
        image = np.where(inside[..., None], layer_colour, image)
    return finish(image, seed + 1)


def aurora(width, height, seed):
    """Soft curtains of light hanging in a night sky."""
    rng = np.random.default_rng(seed)
    u, v = grid(width, height)
    image = np.array([4, 7, 13], np.float32) + np.array([6, 14, 26], np.float32) * v[..., None]
    rays = 0.82 + 0.18 * np.clip(waves(u[:1, :], rng, 10, 25, 90) * 30, -1, 1)          # faint, uneven vertical rays
    for index in range(3):
        centre = 0.22 + index * 0.28 + waves(v[:, :1], rng, 2, 0.4, 1.0) * 0.035          # each curtain leans a little
        spread = rng.uniform(0.09, 0.14)
        curtain = np.exp(-((u - centre) / spread) ** 2)
        rise = np.clip((0.86 - v) / 0.8, 0, 1) ** 1.6 * np.clip(v / 0.10, 0, 1)           # brightest low down, thinning upward
        mix = index / 2
        colour = np.array(DEEP, np.float32) * (1 - mix) + np.array([60, 205, 200], np.float32) * mix
        image += colour * (curtain * rays * rise * 0.8)[..., None]
        image += np.array(LIGHT, np.float32) * (curtain ** 4 * rise * 0.22)[..., None]
    image += np.array(MID, np.float32) * (np.exp(-((v - 0.9) / 0.1) ** 2) * 0.22)[..., None]   # glow along the bottom
    return finish(image, seed + 2)


def halo(width, height, seed):
    """Almost black, with the mark large and faint, like light through glass."""
    u, v = grid(width, height)
    image = np.array([4, 6, 10], np.float32) + np.array([6, 12, 22], np.float32) * (1 - v)[..., None]
    picture = finish(image, seed, vignette=0.2).convert("RGBA")
    mark = fit(round(height * 0.5), MARK)
    position = ((width - mark.width) // 2, (height - mark.height) // 2)
    layer = Image.new("RGBA", (width, height), (0, 0, 0, 0))
    layer.paste(mark, position, mark)
    glow = layer.filter(ImageFilter.GaussianBlur(120))
    glow.putalpha(glow.getchannel("A").point(lambda a: int(a * 0.35)))
    layer.putalpha(layer.getchannel("A").point(lambda a: int(a * 0.16)))
    return Image.alpha_composite(Image.alpha_composite(picture, glow), layer).convert("RGB")


def installer_pictures():
    """Pictures the installer shows: a dark sidebar with the logo, and a dark top bar."""
    target = ROOT / "installer/pixmaps"
    save(fit(round(170 * LOGO.height / LOGO.width)), target / "sidebar-logo.png", optimize=True)   # 170 px wide
    for name, (width, height) in (("sidebar-bg.png", (480, 1600)), ("topbar-bg.png", (2600, 140))):
        u, v = grid(width, height)
        image = np.array([5, 8, 13], np.float32) + np.array([8, 16, 28], np.float32) * (1 - v)[..., None]
        if name.startswith("sidebar"):     # the beam of light, crossing the sidebar low down
            d = (u * 0.30 + v) - 0.78
            image += np.array(MID, np.float32) * (np.exp(-(d / 0.10) ** 2) * 0.35 + np.exp(-(d / 0.018) ** 2) * 0.30)[..., None]
        else:                              # a soft glow toward the right of the bar
            image += np.array(DEEP, np.float32) * (np.exp(-((u - 0.85) / 0.35) ** 2) * 0.45)[..., None]
        image += np.random.default_rng(5).normal(0, 1.0, image.shape).astype(np.float32)
        save(Image.fromarray(np.clip(image, 0, 255).astype(np.uint8), "RGB"), target / name, optimize=True)


WALLPAPERS = []   # filled in as each one is written; saved to branding/wallpapers.json


def wallpaper(folder, title, about, image):
    target = SHARE / "wallpapers" / folder
    save(image, target / "contents/images/3840x2160.jpg", quality=93, subsampling=0)
    save(image.resize((400, 225), Image.LANCZOS), target / "contents/screenshot.jpg", quality=88)
    meta = {"KPlugin": {"Id": folder, "Name": title, "Authors": [{"Name": "Reimei"}]}}
    (target / "metadata.json").write_text(json.dumps(meta, indent=4) + "\n")
    WALLPAPERS.append({"id": folder, "title": title, "about": about})


def beam(with_logo, seed):
    width, height = 3840, 2160
    image = backdrop(width, height, seed)
    if with_logo:
        logo = fit(round(height * 0.17))
        position = ((width - logo.width) // 2, (height - logo.height) // 2)
        glow = Image.new("RGBA", (width, height), (0, 0, 0, 0))
        glow.paste(logo, position, logo)
        glow = glow.filter(ImageFilter.GaussianBlur(90))
        glow.putalpha(glow.getchannel("A").point(lambda a: int(a * 0.55)))
        image = Image.alpha_composite(image.convert("RGBA"), glow)
        image.paste(logo, position, logo)
        image = image.convert("RGB")
    return image


def colour_scheme():
    """Reimei.colors: KDE's Breeze Dark with deeper blue-black surfaces and the logo's blue as accent."""
    source = (ROOT / "branding/BreezeDark.colors").read_text(encoding="utf-8")
    accent = ",".join(map(str, MID))
    out, group = [], ""
    for line in source.splitlines():
        if line.startswith("["):
            group = line
        key, _, value = line.partition("=")
        if key.startswith("Name[") or key.startswith("Name"):
            if key == "Name":
                out.append("Name=Reimei")
            continue
        if key == "ColorScheme":
            line = "ColorScheme=Reimei"
        elif value == "61,174,233":
            line = f"{key}={accent}"
        elif (key in ("BackgroundNormal", "BackgroundAlternate", "activeBackground", "inactiveBackground")
              and group != "[Colors:Selection]" and value.count(",") == 2):
            r, g, b = (int(n) for n in value.split(","))
            if max(r, g, b) < 60 and abs(r - b) < 12:  # only the neutral dark greys
                line = f"{key}={round(r * 0.55)},{round(g * 0.58)},{round(b * 0.66)}"
        out.append(line)
    path = SHARE / "color-schemes/Reimei.colors"
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text("\n".join(out) + "\n", encoding="utf-8")


if __name__ == "__main__":
    logos()
    size = (3840, 2160)
    wallpaper("Reimei", "Reimei", "Beam of light with the logo", beam(True, 1))
    wallpaper("ReimeiDusk", "Reimei Dusk", "Beam of light only", beam(False, 2))
    wallpaper("ReimeiDawn", "Reimei Dawn", "First light on the horizon", dawn(*size, 3))
    wallpaper("ReimeiRidge", "Reimei Ridge", "Mountains in morning haze", ridge(*size, 4))
    wallpaper("ReimeiAurora", "Reimei Aurora", "Curtains of light", aurora(*size, 7))
    wallpaper("ReimeiHalo", "Reimei Halo", "Near black, faint logo", halo(*size, 10))
    (ROOT / "branding/wallpapers.json").write_text(json.dumps(WALLPAPERS, indent=1) + "\n")
    colour_scheme()
    installer_pictures()
    print("Branding assets written to", SHARE)
