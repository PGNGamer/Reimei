#!/usr/bin/env python3
"""Paints the Daybreak wallpaper: one landscape at eight times of the day.

The desktop shows the two pictures nearest to the current time and blends them
(system_files/usr/share/plasma/wallpapers/org.reimei.daybreak), so the light on
the screen moves through the day as it does outside. The sun is a small picture
of its own, which the desktop moves across the sky (a second one is its warmer
look near the horizon); sky.png marks where there is sky, so that the sun can
rise and set behind the hills.
Needs Pillow and NumPy.

    python3 tools/make-daybreak.py            # all pictures, full size
    python3 tools/make-daybreak.py --preview  # one small sheet, /tmp/daybreak.jpg
    python3 tools/make-daybreak.py --strip    # only the card for Reimei Setup
"""
import pathlib
import sys

import numpy as np
from PIL import Image, ImageDraw

ROOT = pathlib.Path(__file__).resolve().parent.parent
OUT = ROOT / "system_files/usr/share/plasma/wallpapers/org.reimei.daybreak/contents/images"
CARD = ROOT / "branding/setup/daybreak.jpg"  # for tools/make-setup-page.py
WIDTH, HEIGHT = 3840, 2160
HORIZON = 0.66  # how far down the picture the sky meets the land


def rgb(text):
    return np.array([int(text[i:i + 2], 16) for i in (1, 3, 5)], dtype=np.float32) / 255


# sky: colours from the top of the picture to the horizon. sun: where its light
# comes from (across, and above the horizon in picture heights), its colour, how
# strong, how wide. haze: the colour distant hills fade into. land: the nearest hill.
TIMES = {
    "night": dict(sky=["#03060c", "#071321", "#0c2338", "#123550"], sun=(.50, -.16, "#2f7fb4", .30, .55), haze="#10314a", land="#02050a", stars=1.0, cloud=.10),
    "firstlight": dict(sky=["#050d1a", "#0b2440", "#15507a", "#4a93b8"], sun=(.30, -.07, "#8fd0ea", .55, .50), haze="#2f6f95", land="#03090f", stars=.45, cloud=.30),
    "daybreak": dict(sky=["#0d2340", "#1f5684", "#6aa3c4", "#ffc2a0"], sun=(.32, .005, "#ff9a6e", 1.0, .42), haze="#a88c96", land="#08131f", stars=.0, cloud=.75),
    "morning": dict(sky=["#1c65a4", "#3f94cd", "#8cc8e8", "#f5e6d2"], sun=(.40, .17, "#ffe2b8", .80, .46), haze="#a9cbdc", land="#0f2c40", stars=.0, cloud=.55),
    "noon": dict(sky=["#1670b8", "#369bdb", "#7cc6ee", "#d3edf8"], sun=(.52, .46, "#ffffff", .55, .55), haze="#a7d3e8", land="#12384f", stars=.0, cloud=.50),
    "afternoon": dict(sky=["#1a5f9c", "#4592c4", "#9cc5d8", "#f7dcae"], sun=(.64, .20, "#ffd897", .85, .48), haze="#b9bfb8", land="#122a3a", stars=.0, cloud=.60),
    "sunset": dict(sky=["#15254a", "#3f4f86", "#a5738f", "#ff9f6b"], sun=(.70, .0, "#ff7d4f", 1.0, .44), haze="#a66a78", land="#0a0f1c", stars=.0, cloud=.90),
    "dusk": dict(sky=["#070d1d", "#14264a", "#34487a", "#8d6f92"], sun=(.72, -.06, "#c9838f", .55, .48), haze="#413f66", land="#04070f", stars=.35, cloud=.45),
}


def smooth(t):
    return t * t * (3 - 2 * t)


def noise(rng, width, height, across, down):
    """Soft random field, `across` by `down` bumps, stretched over the picture."""
    grid = rng.random((down + 3, across + 3)).astype(np.float32)
    x = np.linspace(0, across, width, dtype=np.float32)
    y = np.linspace(0, down, height, dtype=np.float32)
    xi, yi = x.astype(int), y.astype(int)
    xf, yf = smooth(x - xi), smooth(y - yi)[:, None]
    top = grid[yi][:, xi] * (1 - xf) + grid[yi][:, xi + 1] * xf
    low = grid[yi + 1][:, xi] * (1 - xf) + grid[yi + 1][:, xi + 1] * xf
    return top * (1 - yf) + low * yf


def ridge_line(rng, width, base, height, peaks, rough):
    """The top edge of one range of hills, in pixels from the top."""
    x = np.linspace(0, 1, width, dtype=np.float32)
    line = np.zeros(width, dtype=np.float32)
    strength, count = 1.0, peaks
    for _ in range(7):
        points = rng.random(count + 4).astype(np.float32)
        at = x * count
        i = at.astype(int)
        f = smooth(at - i)
        line += strength * (points[i] * (1 - f) + points[i + 1] * f - .5)
        strength *= rough
        count = count * 2 + 1
    return base - line * height


def hills(width, height):
    """Six ranges, the farthest first: how near (0 to 1), and its top edge."""
    rng = np.random.default_rng(41)
    for i in range(6):
        near = i / 5
        base = height * (HORIZON + .005 + .30 * near ** 1.25)
        tall = height * (.075 + .085 * near)
        yield near, ridge_line(rng, width, base, tall, 3 + (i * 2) % 5, .46)


def sun_picture(middle, rim, size=512):
    """Bright in the middle, tinted at the rim, gone at the edge of the square."""
    c = (np.arange(size, dtype=np.float32) + .5) / size * 2 - 1
    far = np.sqrt(c[None, :] ** 2 + c[:, None] ** 2)
    alpha = np.clip(1.25 * np.exp(-(far / .34) ** 2.2) + .30 * np.exp(-(far / .55) ** 1.5), 0, 1) * np.clip((1 - far) * 4, 0, 1)
    tint = np.clip((far - .12) / .5, 0, 1)[..., None]
    sun = np.concatenate([rgb(middle) * (1 - tint) + rgb(rim) * tint, alpha[..., None]], axis=2)
    return Image.fromarray((sun * 255 + .5).astype(np.uint8), "RGBA")


def sky_picture(width=1920, height=1080):
    """White where there is sky, see-through where there is land."""
    rows = np.arange(height, dtype=np.float32)[:, None]
    top = np.min([line for _, line in hills(width, height)], axis=0)
    alpha = np.clip(top[None, :] - rows + .5, 0, 1)
    return Image.fromarray(np.dstack([np.full((height, width, 3), 255, np.uint8), (alpha * 255 + .5).astype(np.uint8)]), "RGBA")


def paint(name, width, height, whole=False):
    """One picture. whole=True also paints the sun where the desktop would draw it."""
    look = TIMES[name]
    # The same numbers every time: the land must stay put while the light changes
    rng = np.random.default_rng(20270102)
    y = np.linspace(0, 1, height, dtype=np.float32)[:, None]
    x = np.linspace(0, 1, width, dtype=np.float32)[None, :]
    aspect = width / height

    # sky
    t = np.clip(y / HORIZON, 0, 1) ** 1.15
    stops = np.array([0, .42, .78, 1], dtype=np.float32)
    colours = np.stack([rgb(c) for c in look["sky"]]) ** 2.2
    picture = np.stack([np.interp(t[:, 0], stops, colours[:, k]) for k in range(3)], axis=1).astype(np.float32)
    picture = np.repeat(picture[:, None, :], width, axis=1)

    # the light of the sun: a wide glow, flattened along the horizon, and a small bright heart
    sun_x, sun_up, sun_colour, strength, wide = look["sun"]
    colour = rgb(sun_colour) ** 2.2
    dx, dy = (x - sun_x) * aspect, (y - (HORIZON - sun_up))
    flat = 1.5 if abs(sun_up) < .1 else 1.1
    far = np.sqrt((dx / flat) ** 2 + dy ** 2)
    glow = np.exp(-(far / wide) ** 1.35 * 3.0) * strength
    heart = np.exp(-(np.sqrt(dx ** 2 + dy ** 2) / .055) ** 2) * (strength ** 2) * (1.3 if whole and sun_up > -.05 else 0)
    picture += glow[..., None] * colour * .85 + heart[..., None] * (colour * .5 + .5)

    # long thin clouds, lit from where the sun is
    if look["cloud"]:
        wisps = noise(rng, width, height, 5, 26) * .55 + noise(rng, width, height, 11, 60) * .3 + noise(rng, width, height, 26, 130) * .15
        band = np.exp(-((y - HORIZON * .62) / (.30)) ** 2)
        cover = np.clip((wisps - .53) * 3.4, 0, 1) * band * look["cloud"]
        lit = np.exp(-(far / (wide * 1.5)) ** 1.2 * 1.6)
        light = (rgb(look["haze"]) ** 2.2) * .55 + colour * (.25 + .9 * lit[..., None])
        picture = picture * (1 - .42 * cover[..., None]) + light * (.42 * cover[..., None])
    else:
        noise(rng, width, height, 5, 26)

    # stars, thinning out towards the horizon
    star_rng = np.random.default_rng(6)
    if look["stars"]:
        for _ in range(int(900 * (width / 3840) ** .5)):
            sx, sy = star_rng.random(), star_rng.random() ** 1.5 * HORIZON * .95
            size, bright = star_rng.random() ** 3, star_rng.random() ** 2.2
            value = look["stars"] * (.10 + .75 * bright) * (1 - sy / HORIZON) ** .7
            px, py = int(sx * (width - 4)) + 2, int(sy * height) + 2
            reach = 1 if size < .82 else 2
            for oy in range(-reach, reach + 1):
                for ox in range(-reach, reach + 1):
                    picture[py + oy, px + ox] += value * np.exp(-(ox * ox + oy * oy) / (.45 + size)) * np.array([.80, .92, 1.0], dtype=np.float32)

    # six ranges of hills, each nearer and darker
    haze, land = rgb(look["haze"]) ** 2.2, rgb(look["land"]) ** 2.2
    rows = np.arange(height, dtype=np.float32)[:, None]
    for near, line in hills(width, height):
        cover = np.clip(rows - line[None, :] + .5, 0, 1)
        depth = np.clip((rows - line[None, :]) / (height * (.10 + .10 * near)), 0, 1)
        tone = haze * (1 - near) ** 1.5 + land * (1 - (1 - near) ** 1.5)
        # light falls on the slopes that face the sun, mist gathers in the valleys
        facing = np.exp(-(((x - sun_x) * aspect) / (.55 + .2 * near)) ** 2) * strength * (1 - near) ** 1.2 * (.55 if sun_up > -.1 else .25)
        mist = depth ** 1.6 * (1 - near) * .5
        ground = tone + (facing * (1 - .6 * depth))[..., None] * colour * .30 + mist[..., None] * (haze - tone)
        picture = picture * (1 - cover[..., None]) + ground * cover[..., None]

    # a little darker at the edges, then a trace of grain so the sky has no steps in it
    edge = 1 - .20 * np.clip(((x - .5) ** 2 * 1.3 + (y - .48) ** 2 * 1.1) * 2, 0, 1)
    picture = np.clip(picture * edge[..., None], 0, None)
    picture = picture / (1 + .12 * picture)  # soft shoulder for the brightest light
    picture = np.clip(picture, 0, 1) ** (1 / 2.2)
    grain = (star_rng.random((height, width)) + star_rng.random((height, width)) - 1).astype(np.float32)[..., None] * (1.3 / 255)
    return Image.fromarray((np.clip(picture + grain, 0, 1) * 255 + .5).astype(np.uint8))


def strip(width=1280, height=176):
    """One day from first light to night, side by side: the card in Reimei Setup."""
    picture = Image.new("RGB", (width, height))
    names = ("firstlight", "daybreak", "noon", "sunset", "night")
    part = width / len(names)
    for i, name in enumerate(names):
        tall = round(height * 1.45)
        scene = paint(name, tall * 32 // 9, tall * 2, whole=True).resize((tall * 16 // 9, tall), Image.LANCZOS)
        top = round(tall * .94) - height
        # the same slant as the horizon bar in the logo
        lean, x0, x1 = height * .30, i * part, (i + 1) * part
        shape = Image.new("L", (width * 2, height * 2), 0)
        edge = [(x0 + lean, 0), (x1 + lean, 0), (x1 - lean, height), (x0 - lean, height)]
        if i == 0:
            edge[0], edge[3] = (-1, 0), (-1, height)
        if i == len(names) - 1:
            edge[1], edge[2] = (width + 1, 0), (width + 1, height)
        ImageDraw.Draw(shape).polygon([(px * 2, py * 2) for px, py in edge], fill=255)
        left = round((x0 + x1) / 2 - scene.width * .5)
        layer = Image.new("RGB", (width, height))
        layer.paste(scene, (left, -top))
        picture.paste(layer, (0, 0), shape.resize((width, height), Image.LANCZOS))
    return picture


def main():
    if "--strip" in sys.argv:
        strip().save(CARD, quality=86, optimize=True)
        return
    if "--preview" in sys.argv:
        sheet = Image.new("RGB", (4 * 640, 2 * 360))
        for i, name in enumerate(TIMES):
            sheet.paste(paint(name, 1280, 720, whole=True).resize((640, 360), Image.LANCZOS), ((i % 4) * 640, (i // 4) * 360))
        sheet.save("/tmp/daybreak.jpg", quality=92)
        return
    OUT.mkdir(parents=True, exist_ok=True)
    sun_picture("#fffdf6", "#ffe9c4").save(OUT / "sun.png", optimize=True)
    sun_picture("#fff6dc", "#ffb070").save(OUT / "sun-low.png", optimize=True)
    sky_picture().save(OUT / "sky.png", optimize=True)
    for name in TIMES:
        paint(name, WIDTH, HEIGHT).save(OUT / f"{name}.jpg", quality=88, subsampling=0, optimize=True)
        print(name, (OUT / f"{name}.jpg").stat().st_size // 1024, "KB")
    strip().save(CARD, quality=86, optimize=True)


if __name__ == "__main__":
    main()
