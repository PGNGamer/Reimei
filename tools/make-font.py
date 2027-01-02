#!/usr/bin/env python3
"""Draws Reimei Sans, the system font.

    python3 tools/make-font.py

Every character is drawn by the code below, from stems, rings and pen strokes; no
other font's outlines are read. All weights come from the same drawings. Writes
    system_files/usr/share/fonts/reimei-sans/ReimeiSans-*.ttf
Run tools/make-setup-page.py afterwards: Reimei's own screens carry the font inside them.

Needs Python 3 with fonttools and skia-pathops (pip install fonttools skia-pathops).
It covers the languages of Europe that use the Latin alphabet. Anything else, such
as Japanese, comes from the system's other fonts (see
system_files/usr/share/fontconfig/conf.avail/51-reimei-sans.conf).

Units: 1000 to the em while drawing, 2000 in the files. y = 0 is the baseline.
"""
import math
import pathlib
import unicodedata

import pathops
from fontTools.fontBuilder import FontBuilder
from fontTools.pens.cu2quPen import Cu2QuPen
from fontTools.pens.ttGlyphPen import TTGlyphPen

OUT = pathlib.Path(__file__).resolve().parent.parent / "system_files/usr/share/fonts/reimei-sans"
XH, CAP, ASC, DESC, O = 530, 712, 745, -205, 11
K = 0.60  # how square the curves are; 0.552 is a circle
UP, DOWN, LEFT, RIGHT = 90, 270, 180, 0


# --- shapes -----------------------------------------------------------------
class Shape:
    def __init__(self, path=None):
        self.p = path or pathops.Path()

    def _op(self, other, op):
        return Shape(pathops.op(self.p, other.p, op, fix_winding=True))

    def __add__(self, o):
        s = self._op(o, pathops.PathOp.UNION)
        # Skia can lose a piece when two edges lie exactly on each other.
        a, b, u = abs(self.p.area), abs(o.p.area), abs(s.p.area)
        if not max(a, b) - 30 <= u <= a + b + 30:
            raise ValueError(f"bad union: {a:.0f} + {b:.0f} gave {u:.0f}")
        return s

    def __sub__(self, o):
        return self._op(o, pathops.PathOp.DIFFERENCE)

    def __and__(self, o):
        return self._op(o, pathops.PathOp.INTERSECTION)

    def map(self, a=1, b=0, c=0, d=1, e=0, f=0):
        return Shape(self.p.transform(a, b, c, d, e, f))

    def move(self, dx, dy=0):
        return self.map(e=dx, f=dy)

    def turn(self, w, h):
        """Half a turn inside a w by h box."""
        return self.map(a=-1, d=-1, e=w, f=h)

    def flip(self, w):
        return self.map(a=-1, e=w)


def draw(cmds):
    s = Shape()
    pen = s.p.getPen()
    for op, *pts in cmds:
        getattr(pen, op)(*pts)
    pen.closePath()
    s.p.simplify(fix_winding=True)
    return s


def poly(*pts):
    return draw([("moveTo", pts[0])] + [("lineTo", p) for p in pts[1:]])


def rect(x0, y0, x1, y1):
    return poly((x0, y0), (x1, y0), (x1, y1), (x0, y1))


def oval(x0, y0, x1, y1, k=K):
    cx, cy = (x0 + x1) / 2, (y0 + y1) / 2
    a, b = (x1 - x0) / 2 * k, (y1 - y0) / 2 * k
    return draw([("moveTo", (x1, cy)),
                 ("curveTo", (x1, cy + b), (cx + a, y1), (cx, y1)),
                 ("curveTo", (cx - a, y1), (x0, cy + b), (x0, cy)),
                 ("curveTo", (x0, cy - b), (cx - a, y0), (cx, y0)),
                 ("curveTo", (cx + a, y0), (x1, cy - b), (x1, cy))])


def ring(x0, y0, x1, y1, v, h, k=K):
    return oval(x0, y0, x1, y1, k) - oval(x0 + v, y0 + h, x1 - v, y1 - h, k)


def dot(cx, cy, d):
    return oval(cx - d / 2, cy - d / 2, cx + d / 2, cy + d / 2, 0.56)


def diag(x0, y0, x1, y1, t):
    """A slanted stroke with flat ends; x0 and x1 are the left edges. Returns it
    `t` thick measured across the stroke."""
    hw = slant(x1 - x0, y1 - y0, t)
    return poly((x0, y0), (x0 + hw, y0), (x1 + hw, y1), (x1, y1))


def slant(dx, dy, t):
    return t * math.hypot(dx, dy) / abs(dy)


def bar(x0, y, x1, t):
    return rect(x0, y - t / 2, x1, y + t / 2)


def pen(nodes, v, h, k=K):
    """A stroke along a smooth line through nodes (x, y, direction, weight=1).
    It is v thick where it runs up or down and h where it runs across."""
    left, right = [], []
    steps = 12
    for n, (a, b) in enumerate(zip(nodes, nodes[1:])):
        (xa, ya, da, *wa), (xb, yb, db, *wb) = a, b
        wa, wb = (wa or [1])[0], (wb or [1])[0]
        ua = (math.cos(math.radians(da)), math.sin(math.radians(da)))
        ub = (math.cos(math.radians(db)), math.sin(math.radians(db)))
        dx, dy = xb - xa, yb - ya
        straight = abs((da - db + 180) % 360 - 180) < 30
        kk = 1 / 3 if straight else k
        la, lb = abs(dx * ua[0] + dy * ua[1]) * kk, abs(dx * ub[0] + dy * ub[1]) * kk
        cross = ua[0] * ub[1] - ua[1] * ub[0]
        if not straight and abs((da - db + 180) % 360 - 180) < 60:
            # Where the two directions meet; the handles go part of the way there.
            ta, tb = (dx * ub[1] - dy * ub[0]) / cross, (ua[0] * dy - ua[1] * dx) / cross
            if ta > 0 and tb > 0:
                turn = math.acos(ua[0] * ub[0] + ua[1] * ub[1])
                kk = k * 4 / 3 * math.tan(turn / 4) / math.tan(turn / 2) / 0.5523
                la, lb = ta * kk, tb * kk
        p = [(xa, ya), (xa + ua[0] * la, ya + ua[1] * la), (xb - ub[0] * lb, yb - ub[1] * lb), (xb, yb)]
        for i in range(0 if n == 0 else 1, steps + 1):
            t = i / steps
            m = 1 - t
            x, y = (m**3 * p[0][j] + 3 * m * m * t * p[1][j] + 3 * m * t * t * p[2][j] + t**3 * p[3][j] for j in (0, 1))
            tx, ty = (3 * m * m * (p[1][j] - p[0][j]) + 6 * m * t * (p[2][j] - p[1][j]) + 3 * t * t * (p[3][j] - p[2][j]) for j in (0, 1))
            s = math.hypot(tx, ty)
            tx, ty = tx / s, ty / s
            e = t * t * (3 - 2 * t)
            th = math.hypot(v * ty, h * tx) * (wa * (1 - e) + wb * e) / 2
            left.append((x - ty * th, y + tx * th))
            right.append((x + ty * th, y - tx * th))

    def through(pts):
        for i in range(0, len(pts) - 2, 2):
            (ax, ay), (bx, by), (cx, cy) = pts[i:i + 3]
            yield ("qCurveTo", (2 * bx - (ax + cx) / 2, 2 * by - (ay + cy) / 2), (cx, cy))

    right.reverse()
    return draw([("moveTo", left[0]), *through(left), ("lineTo", right[0]), *through(right)])


# --- letters ----------------------------------------------------------------
def letters(V, H):
    """All characters for stem thickness V and crossbar thickness H, as
    {character: (shape, left space, width, right space)}."""
    G = {}
    e = (V - 86) * 0.72      # heavier letters are a little wider
    sb = 72 - (V - 86) * 0.2   # space beside a straight stem
    rb = 43 - (V - 86) * 0.17  # beside a round
    db = 14 - (V - 86) * 0.06  # beside a diagonal
    CV, CH = V * 1.07, H * 1.06  # capitals are drawn slightly heavier
    D = V * 1.28                 # dots

    def put(c, shape, w, l, r=None):
        G[c] = (shape, l, w, l if r is None else r)

    def arch(x0, x1, top, v=V, h=H, low=0, side=None):
        """The shoulder of n: leaves the stem at x0 thin, comes down at x1."""
        w = x1 - x0
        j, xm, ry, ri = x0 + v * 0.42, x0 + w * 0.56, side or w * 0.47, (side or w * 0.47) - h * 0.62
        xi = xm - v * 0.06
        q = lambda a, b: a + (b - a) * K
        return draw([("moveTo", (x1, low)), ("lineTo", (x1, top - ry)),
                     ("curveTo", (x1, q(top - ry, top)), (q(xm, x1), top), (xm, top)),
                     ("curveTo", (q(xm, j), top), (j, q(top - ry, top)), (j, top - ry)),
                     ("lineTo", (j, top - ry - 60)), ("lineTo", (x0 + v, top - ry - 60)), ("lineTo", (x0 + v, top - h - ri)),
                     ("curveTo", (x0 + v, q(top - h - ri, top - h)), (q(xi, x0 + v), top - h), (xi, top - h)),
                     ("curveTo", (q(xi, x1 - v), top - h), (x1 - v, q(top - h - ri, top - h)), (x1 - v, top - h - ri)),
                     ("lineTo", (x1 - v, low))])

    # n h m u r
    w = 438 + e
    n = rect(0, 0, V, XH) + arch(0, w, XH + O)
    put("n", n, w, sb, sb - 6)
    put("h", rect(0, 0, V, ASC) + arch(0, w, XH + O), w, sb, sb - 6)
    put("u", n.turn(w, XH), w, sb - 6, sb)
    a = 384 + e * 0.9
    m = rect(0, 0, V, XH) + arch(0, a, XH + O, side=178) + arch(a - V, 2 * a - V, XH + O, side=178)
    put("m", m, 2 * a - V, sb, sb - 6)
    r = rect(0, 0, V, XH) + (arch(0, w, XH + O) & rect(0, XH * 0.45, w * 0.59, XH + 50))
    put("r", r, w * 0.59, sb, 22)

    # o and the letters built on a bowl
    w = 498 + e
    put("o", ring(0, -O, w, XH + O, V, H), w, rb)
    w = 484 + e
    bowl = oval(V * 0.34, -O, w, XH + O) - oval(V + 0.5, H - O, w - V, XH + O - H)
    put("b", bowl + rect(0, 0, V, ASC), w, sb, rb)
    put("p", bowl + rect(0, DESC, V, XH), w, sb, rb)
    put("d", (bowl + rect(0, 0, V, ASC)).flip(w), w, rb, sb)
    put("q", (bowl + rect(0, DESC, V, XH)).flip(w), w, rb, sb)
    c = w - V / 2
    tail = pen([(c, 200, DOWN), (c, -30, DOWN), (w * 0.49, DESC + H / 2 - 6, LEFT), (38, DESC + H / 2 + 26, 152)], V, H)
    put("g", bowl.flip(w) + rect(w - V, 0, w, XH) + tail, w, rb, sb)
    w = 462 + e
    put("c", ring(0, -O, w, XH + O, V, H) - rect(w * 0.52, 172, w + 9, XH - 172), w, rb, rb - 12)
    w = 484 + e
    mid = 274
    put("e", ring(0, -O, w, XH + O, V, H) - rect(w * 0.52, 150, w + 9, mid - H * 0.47) + bar(V * 0.6, mid, w - V * 0.45, H * 0.94), w, rb, rb - 4)

    # a
    w = 432 + e
    c = w - V / 2
    top = pen([(c, 0, UP), (c, XH - 178, UP), (w * 0.5, XH + O - H / 2, LEFT), (V / 2 + 20, XH - 150, DOWN)], V, H)
    lo = pen([(c, 312 - H / 2, LEFT), (w * 0.5, 312 - H / 2 - 4, LEFT), (V / 2, 148, DOWN), (w * 0.43, H / 2 - O, RIGHT),
              (w - V * 0.62, 190, UP, 0.72)], V, H * 0.96)
    put("a", top + lo + rect(w - V, 0, w, 200), w, rb - 4, sb - 6)

    def ess(w, h, v, hh, up=0.735, lo=0.255):
        hi, t = h + O, hh / 2
        return pen([(w - v / 2 - w * 0.03, h * up - 6, UP), (w * 0.5, hi - t, LEFT), (v / 2 + w * 0.025, h * up, DOWN),
                    (w * 0.5, h * 0.505, -17, 1.14), (w - v / 2, h * lo, DOWN), (w * 0.5, t - O, LEFT), (v / 2, h * lo + 6, UP)], v, hh, 0.58)
    w = 428 + e
    put("s", ess(w, XH, V * 0.98, H * 0.96), w, rb - 6)

    # narrow letters
    put("i", rect(0, 0, V, XH) + dot(V / 2, ASC - D / 2 + 6, D), V, sb)
    put("l", rect(0, 0, V, ASC), V, sb)
    j = pen([(V / 2, XH, DOWN), (V / 2, -62, DOWN), (-88, DESC + H / 2, LEFT), (-122, DESC + H / 2, LEFT)], V, H, 0.66)
    put("j", j + dot(V / 2, ASC - D / 2 + 6, D), V, sb)
    x = 74
    s = x + V / 2
    w = 300 + e * 0.6
    f = pen([(s, 0, UP), (s, ASC - 142, UP), (s + 128 + e * .3, ASC - H / 2 + 3, RIGHT), (w + 8, ASC - H / 2 + 3, RIGHT)], V, H, 0.64)
    put("f", f + rect(0, XH - H, w, XH), w, 20, 14)
    t = pen([(s, XH + 142, DOWN), (s, 136, DOWN), (s + 124 + e * .3, H / 2 - 3, RIGHT), (w + 4, H / 2 - 3, RIGHT)], V, H, 0.64)
    put("t", t + rect(0, XH - H, w, XH), w, 20, 24)

    # diagonals
    DV = V * 0.97

    def vee(w, h, t, y0=0):
        hw = slant(w / 2, h, t)
        for _ in range(4):
            hw = slant(w / 2 - hw / 2, h, t)
        c = w / 2
        l = poly((0, h), (hw, h), (c + hw / 2, y0), (c - hw / 2, y0))
        return l + l.flip(w), hw
    w = 490 + e
    v, hw = vee(w, XH, DV)
    put("v", v, w, db)
    # y: a v whose right stroke carries on into the tail
    k = (w - hw - (w / 2 - hw / 2)) / XH
    yb = -108
    xb = w / 2 + yb * k
    ang = math.degrees(math.atan2(-1, -k))
    y = v + diag(w / 2 - hw / 2 + yb * k, yb, w - hw, XH, DV)
    y = y + pen([(xb - yb * k * 0.3, yb * 0.7, ang, 0.98), (xb - 2, yb, ang, 0.98), (52, DESC + H / 2, LEFT), (18, DESC + H / 2, LEFT)], DV, H, 0.5)
    put("y", y, w, db)

    def dub(w, h, t, peak):
        q = w * 0.268
        hw = vee(2 * q, h, t)[1]
        c = w / 2
        v1 = poly((0, h), (hw, h), (q + hw / 2, 0), (q - hw / 2, 0))
        s = hw * 0.98
        v2 = poly((c - s / 2, peak), (c + s / 2, peak), (q + hw / 2, 0), (q - hw / 2, 0))
        half = v1 + v2
        return half + half.flip(w)
    w = 738 + e * 1.3
    put("w", dub(w, XH, DV * 0.96, XH), w, db + 2)
    w = 470 + e
    def ex(w, h, t):
        hw = slant(w - t * 1.2, h, t)
        hw = slant(w - hw, h, t)
        s = poly((0, 0), (hw, 0), (w, h), (w - hw, h))
        return s + s.flip(w)
    put("x", ex(w, XH, DV), w, db + 2)
    def zed(w, h, v, hh):
        hw = slant(w - 130, h - 2 * hh, v)
        return rect(8, h - hh, w - 2, h) + rect(0, 0, w, hh) + poly((0, hh), (hw, hh), (w - 2, h - hh), (w - 2 - hw, h - hh))
    w = 420 + e
    put("z", zed(w, XH, V * 0.98, H), w, rb - 6)

    def kay(w, h, t, v, full):
        hw = slant(w * 0.72, h * 0.62, t)
        up = poly((v * 0.5, h * 0.30), (v * 0.5, h * 0.30 + t * 1.32), (w - 14 - hw * 0.98, h), (w - 14 + hw * 0.16, h))
        # The leg runs up into the middle of the arm.
        jx, jy, top = v + (w - v) * 0.30, h * 0.60, h * 0.60 + t
        lw = slant(w * 0.6, h * 0.6, t)
        lx = jx - lw * 0.44
        lx -= (w - lw - lx) / jy * t
        lo = poly((w - lw, 0), (w, 0), (lx + lw, top), (lx, top))
        line = poly((0, h * 0.30 + t * 0.6), (w - 14 - hw * 0.45, h), (w + 200, h), (w + 200, -50), (0, -50))
        return rect(0, 0, v, full) + up + (lo & line)
    w = 452 + e
    put("k", kay(w, XH, DV, V, ASC), w, sb, db - 2)

    # --- capitals
    hgt = rect(0, 0, CV, CAP)
    w = 560 + e
    put("H", hgt + hgt.move(w - CV) + bar(0, CAP * 0.515, w, CH), w, sb + 8)
    put("I", hgt, CV, sb + 10)
    w = 452 + e
    arm = lambda y, x: rect(0, y, x, y + CH)
    put("E", hgt + arm(0, w) + arm(CAP - CH, w - 2) + arm(CAP * 0.515 - CH / 2, w - 26), w, sb + 8, rb - 2)
    put("F", hgt + arm(CAP - CH, w - 8) + arm(CAP * 0.485 - CH / 2, w - 38), w - 8, sb + 8, 32)
    put("L", hgt + arm(0, w - 18), w - 18, sb + 8, 32)
    w = 556 + e
    put("T", rect(w / 2 - CV / 2, 0, w / 2 + CV / 2, CAP) + rect(0, CAP - CH, w, CAP), w, 32)

    def dee(y0, y1, w, v, h, r):
        """A stem side plus a round right side, with flat top and bottom."""
        def half(x1, a, b, r, x0):
            c = (a + b) / 2
            ry = (b - a) / 2
            return draw([("moveTo", (x0, a)), ("lineTo", (x1 - r, a)), ("curveTo", (x1 - r * (1 - K), a), (x1, c - ry * K), (x1, c)),
                         ("curveTo", (x1, c + ry * K), (x1 - r * (1 - K), b), (x1 - r, b)), ("lineTo", (x0, b))])
        return half(w, y0, y1, r, 0) - half(w - v, y0 + h, y1 - h, r - v * 0.72, v)
    w = 582 + e
    put("D", dee(0, CAP, w, CV, CH, 330) , w, sb + 8, rb + 2)
    w = 484 + e
    pm = CAP * 0.405
    put("P", hgt + dee(pm, CAP, w, CV, CH, 215), w, sb + 8, rb - 12)
    lw = slant(200, pm, CV)
    put("R", hgt + dee(pm + 6, CAP, w, CV, CH, 215) + poly((w * 0.47, pm + 30), (w * 0.47 + lw, pm + 30), (w + 12, 0), (w + 12 - lw, 0)), w + 12, sb + 8, 32)
    w = 498 + e
    bm = CAP * 0.525
    put("B", hgt + dee(bm - CH / 2, CAP, w - 26, CV * 0.98, CH, 195) + dee(0, bm + CH / 2, w, CV, CH, 215), w, sb + 8, rb - 4)
    w = 658 + e
    Oh = ring(0, -O, w, CAP + O, CV, CH)
    put("O", Oh, w, rb + 2)
    qt = slant(150, 190, CV)
    put("Q", Oh + poly((w * 0.56, 190), (w * 0.56 + qt, 190), (w + 4, -28), (w + 4 - qt, -28)), w, rb + 2)
    w = 622 + e
    Ce = ring(0, -O, w, CAP + O, CV, CH)
    put("C", Ce - rect(w * 0.5, 232, w + 9, CAP - 232), w, rb + 2, rb - 8)
    w = 634 + e
    gy = CAP * 0.51
    Ge = ring(0, -O, w, CAP + O, CV, CH) - rect(w * 0.5, gy, w + 9, CAP - 228)
    Ge = Ge + rect(w * 0.54, gy - CH, w - CV / 2, gy)
    put("G", Ge, w, rb + 2, rb + 12)
    w = 530 + e
    put("S", ess(w, CAP, CV, CH), w, rb - 4)
    w = 556 + e
    U = pen([(CV / 2, CAP, DOWN), (CV / 2, 236, DOWN), (w / 2, CH / 2 - O, RIGHT), (w - CV / 2, 236, UP), (w - CV / 2, CAP, UP)], CV, CH)
    put("U", U, w, sb + 4)
    w = 428 + e
    J = pen([(CV / 2, 205, DOWN), (w * 0.49, CH / 2 - O, RIGHT), (w - CV / 2, 226, UP), (w - CV / 2, CAP, UP)], CV, CH)
    put("J", J, w, 30, sb + 4)
    DC = CV * 0.96
    w = 650 + e
    av, hw = vee(w, CAP, DC)
    put("V", av, w, db - 4)
    A = av.map(d=-1, f=CAP)
    yb = CAP * 0.285
    inset = (w / 2 - hw / 2) * (yb / CAP) + hw * 0.5
    put("A", A + bar(inset, yb, w - inset, CH * 0.97), w, db - 2)
    w = 930 + e * 1.4
    put("W", dub(w, CAP, DC * 0.96, CAP), w, db)
    w = 616 + e
    put("X", ex(w, CAP, DC), w, db + 2)
    w = 614 + e
    yw = slant(w / 2 - CV, CAP * 0.6, DC)
    ym = CAP * 0.40
    yl = poly((0, CAP), (yw, CAP), (w / 2 + CV / 2, ym - 30), (w / 2 + CV / 2, ym - 60), (w / 2 - CV / 2, ym - 60), (w / 2 - CV / 2, ym))
    put("Y", yl + yl.flip(w) + rect(w / 2 - CV / 2, 0, w / 2 + CV / 2, ym), w, db - 4)
    w = 522 + e
    put("Z", zed(w, CAP, CV * 0.98, CH), w, rb - 6)
    w = 562 + e
    put("K", kay(w, CAP, DC, CV, CAP), w, sb + 8, db)
    w = 574 + e
    put("N", hgt + hgt.move(w - CV) + poly((0, CAP), (CV * 1.12, CAP), (w, 0), (w - CV * 1.12, 0)), w, sb + 8)
    w = 690 + e * 1.3
    mw = CV * 1.16
    ml = poly((0, CAP), (mw, CAP), (w / 2 + mw * 0.42, 60), (w / 2 - mw * 0.42, 60)) + poly((w, CAP), (w - mw, CAP), (w / 2 - mw * 0.42, 60), (w / 2 + mw * 0.42, 60))
    put("M", hgt + hgt.move(w - CV) + ml, w, sb + 8)

    # --- figures: all the same width, so that changing numbers stay still
    FW = 622 + e * 0.9
    fv, fh = V * 1.03, H * 1.03

    def fig(c, shape, w, dx=0):
        l = (FW - w) / 2 + dx
        put(c, shape, w, l, FW - w - l)
    w = 496 + e
    fig("0", ring(0, -O, w, CAP + O, fv, fh), w)
    x1 = 262 + e * 0.5
    fig("1", rect(x1 - fv, 0, x1, CAP) + poly((x1 - fv * 0.5, CAP), (x1 - fv, CAP), (0, CAP - 152), (0, CAP - 152 - fh * 1.22), (x1 - fv * 0.5, CAP - fh * 0.92)), x1, -22)
    w = 478 + e
    two = pen([(fv / 2 + 4, CAP * 0.70, UP), (w * 0.49, CAP + O - fh / 2, LEFT + 180), (w - fv / 2 - 6, CAP * 0.715, DOWN), (w * 0.62, CAP * 0.385, 226, 1.04),
               (fv * 0.62, fh * 0.62, 222, 1.04)], fv, fh, 0.56)
    fig("2", (two & rect(-20, fh * 0.5, w, CAP + 50)) + rect(2, 0, w, fh) + (two & rect(2, 0, w, fh)), w)
    w = 492 + e
    m3 = CAP * 0.525
    top3 = pen([(fv / 2 + 14, CAP * 0.745, UP), (w * 0.49, CAP + O - fh / 2, RIGHT), (w - fv / 2 - 22, CAP * 0.752, DOWN), (w * 0.50, m3, LEFT), (w * 0.34, m3, LEFT)], fv, fh * 0.98)
    bot3 = pen([(w * 0.34, m3, RIGHT), (w * 0.50, m3, RIGHT), (w - fv / 2, CAP * 0.268, DOWN), (w * 0.49, fh / 2 - O, LEFT), (fv / 2, CAP * 0.25, UP)], fv, fh * 0.98)
    fig("3", top3 + bot3, w)
    w = 524 + e
    s4 = w - 104 - fv
    y4 = 158
    hw4 = slant(s4, CAP - y4, fv)
    fig("4", rect(s4, 0, s4 + fv, CAP) + rect(0, y4 - 4, w, y4 - 4 + fh) + poly((0, y4 + fh - 6), (s4 - hw4 * 0.16, CAP), (s4 + fv * 0.6, CAP), (s4 + fv * 0.6, CAP - 30), (hw4 * 0.93, y4 + fh - 6), (hw4, y4), (0, y4)), w, 2)
    w = 484 + e
    five = pen([(34 + fv * 0.5, 374, 32, 0.94), (w * 0.52, 462 - fh / 2, RIGHT), (w - fv / 2, 226, DOWN), (w * 0.49, fh / 2 - O, LEFT), (fv / 2, 178, UP)], fv, fh)
    five = five - rect(-60, 250, 34 + fv * 0.93, CAP)
    fig("5", five + poly((34, 338), (58, CAP), (58 + fv, CAP), (34 + fv, 338)) + rect(58, CAP - fh, w - 34, CAP), w)
    w = 498 + e
    six = ring(0, -O, w, 456, fv, fh) + pen([(fv / 2 + 1, 235, UP), (fv / 2 + 1, 330, UP), (w * 0.535, CAP + O - fh / 2, RIGHT), (w - fv / 2 - 18, CAP * 0.765, DOWN)], fv, fh, 0.62)
    fig("6", six, w)
    fig("9", six.turn(w, CAP), w)
    w = 468 + e
    x7 = w * 0.215
    h7 = slant(w - x7, CAP, fv)
    h7 = slant(w - x7 - h7, CAP, fv)
    fig("7", rect(0, CAP - fh, w, CAP) + poly((x7, 0), (x7 + h7, 0), (w, CAP - fh), (w, CAP), (w - h7, CAP)), w)
    w = 498 + e
    m8 = CAP * 0.535
    fig("8", ring(20, m8 - fh / 2, w - 20, CAP + O, fv * 0.98, fh * 0.96) + ring(0, -O, w, m8 + fh / 2, fv, fh * 0.96), w)

    # --- punctuation
    Dp = D * 1.02
    put(".", dot(Dp / 2, Dp / 2, Dp), Dp, 72)
    put("\u00b7", dot(Dp / 2, XH / 2 + 8, Dp), Dp, 72)
    put(":", dot(Dp / 2, Dp / 2, Dp) + dot(Dp / 2, XH - Dp / 2, Dp), Dp, 78)
    comma = dot(Dp / 2, Dp / 2, Dp) + poly((Dp * 0.42, Dp * 0.25), (Dp, Dp * 0.5), (Dp * 0.99, Dp * 0.32), (Dp * 0.56, -Dp * 0.92), (Dp * 0.06, -Dp * 0.92))
    put(",", comma, Dp, 68)
    put(";", comma + dot(Dp / 2, XH - Dp / 2, Dp), Dp, 76)
    put("\u2026", dot(Dp / 2, Dp / 2, Dp) + dot(Dp / 2 + 262, Dp / 2, Dp) + dot(Dp / 2 + 524, Dp / 2, Dp), Dp + 524, 84)
    ex_ = poly((Dp * 0.06, CAP), (Dp * 0.94, CAP), (Dp * 0.80, 218), (Dp * 0.20, 218))
    put("!", ex_ + dot(Dp / 2, Dp / 2, Dp), Dp, 84)
    tick = lambda x: poly((x, CAP), (x + V * 0.98, CAP), (x + V * 0.84, CAP - 232), (x + V * 0.14, CAP - 232))
    put("'", tick(0), V, 72)
    put('"', tick(0) + tick(V + 84), 2 * V + 84, 72)
    up = comma.turn(Dp, 0).move(0, CAP - Dp)
    dn = comma.move(0, CAP - Dp)
    put("\u2018", up, Dp, 58)
    put("\u2019", dn, Dp, 58)
    put("\u201c", up + up.move(Dp + 62), 2 * Dp + 62, 58)
    put("\u201d", dn + dn.move(Dp + 62), 2 * Dp + 62, 58)
    w = 436 + e
    q = pen([(V / 2 + 2, CAP * 0.725, UP), (w * 0.5, CAP + O - H / 2, RIGHT), (w - V / 2, CAP * 0.735, DOWN), (w * 0.62, CAP * 0.475, 228), (w * 0.49, 222, DOWN)], V, H, 0.56)
    put("?", q + dot(w * 0.49, Dp / 2, Dp), w, 46)
    put("-", bar(0, 268, 288, H * 1.04), 288, 62)
    put("\u2013", bar(0, 268, 500, H * 1.0), 500, 52)
    put("\u2014", bar(0, 268, 850, H * 1.0), 850, 52)
    put("_", bar(0, -92, 520, H * 0.95), 520, 10)
    mw = 478
    y = CAP * 0.475
    put("+", bar(0, y, mw, H) + rect(mw / 2 - H * .52, y - mw / 2, mw / 2 + H * .52, y + mw / 2), mw, 68)
    put("=", bar(0, y + 92, mw, H) + bar(0, y - 92, mw, H), mw, 68)
    g = 1 / math.sqrt(2)
    cross = (bar(-250, 0, 250, H) + rect(-H / 2, -250, H / 2, 250)).map(a=g, b=g, c=-g, d=g)
    put("\u00d7", cross.move(210, y), 420, 84)
    ch = lambda w, h, t: poly((0, h / 2 - t * .54), (w, h - t * 1.1), (w, h), (0, h / 2 + t * .54)) + poly((0, h / 2 + t * .54), (w, t * 1.1), (w, 0), (0, h / 2 - t * .54))
    gt = ch(mw - 20, 440, H).move(0, y - 220)
    put("<", gt, mw - 20, 76)
    put(">", gt.flip(mw - 20), mw - 20, 76)
    sl = diag(0, -70, 300, CAP + 46, V * 0.9)
    sw = 300 + slant(300, CAP + 116, V * 0.9)
    put("/", sl, sw, 22)
    put("\\", sl.flip(sw), sw, 22)
    put("|", rect(0, DESC, V * 0.88, ASC + 30), V * 0.88, 104)
    par = pen([(212 - 4, ASC + 26, 232), (V / 2 - 2, 272, DOWN), (212 - 4, -202, 308)], V * 0.97, V * 0.97, 0.56)
    par = par & rect(-40, -186, 400, ASC + 12)
    pw = 236 + e * 0.4
    put("(", par, pw, 62, 26)
    put(")", par.flip(pw), pw, 26, 62)
    bw = 196 + e * 0.4
    br = rect(0, -172, V * 0.95, ASC + 6) + rect(0, -172, bw, -172 + H * 0.95) + rect(0, ASC + 6 - H * 0.95, bw, ASC + 6)
    put("[", br, bw, 84, 30)
    put("]", br.flip(bw), bw, 30, 84)
    cw = 246 + e * 0.4
    sc = 96 + V / 2
    hb = H * 0.95
    cu = pen([(cw, ASC + 6 - hb / 2, LEFT), (cw - 40, ASC + 6 - hb / 2, LEFT), (sc, ASC - 120, DOWN), (sc, 390, DOWN), (22, 287, LEFT), (0, 287, LEFT)], V * 0.95, hb, 0.7)
    put("{", cu + cu.map(d=-1, f=574), cw, 32, 30)
    put("}", (cu + cu.map(d=-1, f=574)).flip(cw), cw, 30, 32)
    hx = 100
    hsh = diag(70, 0, 70 + hx, CAP, H) + diag(290, 0, 290 + hx, CAP, H) + bar(18, CAP * 0.67, 542, H * 0.92) + bar(0, CAP * 0.33, 524, H * 0.92)
    put("#", hsh, 542, 42)
    w = 530 + e
    put("$", ess(w, CAP, CV * 0.97, CH * 0.95) + rect(w / 2 - H * .46, CAP - 20, w / 2 + H * .46, CAP + 92) + rect(w / 2 - H * .46, -92, w / 2 + H * .46, 20), w, 46)
    pr = ring(0, 0, 268 + e * .5, 348, V * 0.86, H * 0.86)
    pw = 760 + e
    put("%", pr.move(0, CAP + O - 348) + pr.move(pw - 268 - e * .5, -O) + diag(pw * 0.235, 0, pw * 0.67, CAP, H * 0.94), pw, 44)
    w = 604 + e
    amp = pen([(w + 12, -42, 132, 1), (w * 0.33, CAP * 0.60, 128, 1), (w * 0.235, CAP * 0.785, UP), (w * 0.43, CAP + O - H / 2, RIGHT), (w * 0.645, CAP * 0.79, DOWN),
               (w * 0.44, CAP * 0.545, 212), (V / 2, CAP * 0.255, DOWN), (w * 0.375, H / 2 - O, RIGHT), (w * 0.86, CAP * 0.46, 82)], V, H, 0.50)
    put("&", amp - rect(w * 0.6, -90, w + 90, 0), w, 42, 24)
    st = Shape()
    for i in range(5):
        a = math.radians(90 + 72 * i)
        ux, uy = math.cos(a), math.sin(a)
        r0, t = 158, H * 0.5
        st = st + poly((-uy * t, ux * t), (ux * r0 - uy * t, uy * r0 + ux * t), (ux * r0 + uy * t, uy * r0 - ux * t), (uy * t, -ux * t))
    put("*", st.move(156, CAP - 150), 312, 42)
    ca = poly((0, 0), (H * 1.22, 0), (190, 236), (190, 322), (146, 322))
    put("^", (ca + ca.flip(380)).move(0, CAP - 322), 380, 58)
    put("`", poly((0, CAP + 20), (V * 1.15, CAP + 20), (V * 1.15 + 86, CAP - 118), (V * 0.35 + 86, CAP - 118)), V * 1.15 + 86, 60)
    tl = pen([(H * .5, y - 66, UP), (132, y + 58, RIGHT), (239, y, -38), (346, y - 58, RIGHT), (478 - H * .5, y + 66, UP)], H * 0.96, H * 0.96, 0.5)
    put("~", tl, 478, 64)
    put("\u00b0", ring(0, CAP - 262, 262, CAP + O, H * 0.95, H * 0.9), 262, 48)
    put("\u2022", dot(118, CAP * 0.45, 236), 236, 84)
    w = 850
    at = pen([(w * 0.755, -104 + H * .42, 204), (w * 0.5, -118 + H * .42, LEFT), (H * .44, 300, UP), (w * 0.51, CAP + 14 - H * .42, RIGHT), (w - H * .44, 330, DOWN),
              (w * 0.79, 128, LEFT), (w * 0.685, 226, UP), (w * 0.705, 486, 86)], H * 0.88, H * 0.84, 0.56)
    put("@", at + ring(w * 0.235, 118, w * 0.70, 500, V * 0.86, H * 0.86), w, 54)
    ar = bar(0, y, 585, H) + ch(232, 452, H).flip(232).move(354, y - 226)
    put("\u2192", ar, 586, 62)
    put("\u2190", ar.flip(586), 586, 62)
    G[" "] = (Shape(), 0, 0, 268)
    return G


# --- accented letters, other Latin letters and signs -------------------------
def extend(G, V, H):
    """Add what is made from the characters in G."""
    e = (V - 86) * 0.72
    D = V * 1.28
    CV, CH = V * 1.07, H * 1.06
    T = min(V * 0.88, 104)  # thickness of accents
    UPPER = 176   # how much higher accents sit on capitals

    def put(c, shape, w, l, r=None):
        G[c] = (shape, l, w, l if r is None else r)

    def like(c, base, more, cut=None):
        """c is the character `base` with more added (or cut away first)."""
        s, l, w, r = G[base]
        G[c] = ((s - cut if cut else s) + more, l, w, r)

    put("\u0131", rect(0, 0, V, XH), V, G["i"][1])
    j = pen([(V / 2, XH, DOWN), (V / 2, -62, DOWN), (-88, DESC + H / 2, LEFT), (-122, DESC + H / 2, LEFT)], V, H, 0.66)
    put("\u0237", j, V, G["j"][1])

    # Accents, centred on x = 0, at the height for small letters
    lo, hi = 596, 742
    acute = poly((-T * 0.72, lo), (T * 0.18, lo), (T * 0.62 + 52, hi), (-T * 0.52 + 52, hi))
    hat = poly((-132, lo), (-132 + T * 1.02, lo), (0, hi - T * 0.95), (132 - T * 1.02, lo), (132, lo), (T * 0.56, hi), (-T * 0.56, hi))
    dd = D * 0.88
    gap = max(92, dd * 0.5 + 34)
    marks = {
        "\u0301": acute,
        "\u0300": acute.map(a=-1),
        "\u0302": hat,
        "\u030c": hat.map(d=-1, f=lo + hi),
        "\u0308": dot(-gap, 668, dd) + dot(gap, 668, dd),
        "\u0307": dot(0, 672, D * 0.94),
        "\u0304": bar(-122, 664, 122, H * 0.86),
        "\u0303": pen([(-138 + T * 0.42, 624, UP), (-66, 708, RIGHT), (0, 668, -42), (66, 628, RIGHT), (138 - T * 0.42, 712, UP)], T * 0.84, T * 0.84, 0.5),
        "\u0306": pen([(-118, 742, DOWN), (0, 596 + H * 0.45, RIGHT), (118, 742, UP)], T * 0.9, H * 0.9),
        "\u030a": ring(-103, 578, 103, 784, T * 0.66, T * 0.66, 0.56),
        "\u030b": acute.move(-T * 0.62 - 42) + acute.move(T * 0.62 + 22),
    }
    below = {
        "\u0327": pen([(-4, 6, DOWN), (0, -50, 312), (62, -118, DOWN), (-8, -176, LEFT), (-74, -160, 158)], T * 0.72, T * 0.66, 0.56),
        "\u0328": pen([(44, 14, 228), (-36, -98, DOWN), (30, -172, RIGHT), (70, -164, 18)], T * 0.76, T * 0.7, 0.56),
        "\u0326": G[","][0].map(a=0.86, d=0.86, e=-D * 0.43, f=-62 - D * 0.86),
    }
    # Where a hook joins, measured from the left of the letter; the middle if not listed
    hook = {"a": lambda w: w - V * 0.62, "e": lambda w: w * 0.62, "u": lambda w: w - V * 0.62, "A": lambda w: w - V * 0.75, "E": lambda w: w - 70}
    want = [chr(c) for c in (*range(0xC0, 0x180), 0x218, 0x219, 0x21A, 0x21B)]
    for c in want:
        d = unicodedata.normalize("NFD", c)
        if len(d) != 2 or d[0] not in G or c in "\u010f\u013d\u013e\u0165":
            continue
        base, mark = d
        if mark == "\u0327" and base not in "cCsStT":
            mark = "\u0326"  # Latvian letters are written with a comma
        if mark in below:
            s, l, w, r = G[base]
            x = hook[base](w) if mark == "\u0328" and base in hook else w / 2
            if c == "\u0123":  # g has no room below
                more = G["\u2018"][0].move(w / 2 - D * 0.5, 596 - CAP + D * 1.94)
            else:
                more = below[mark].move(x)
            G[c] = (s + more, l, w, r)
            continue
        s, l, w, r = G[{"i": "\u0131", "j": "\u0237"}.get(base, base)]
        x = w / 2 + {"L": -w / 2 + CV / 2, "G": 12, "J": w / 2 - CV / 2}.get(base, 0)
        m = marks[mark]
        high = base.isupper() or base in "hlk"
        if base == "A" and mark == "\u030a":
            m = m.move(0, -26)
        m = m.move(x, UPPER if high else 0)
        if w < 160:  # keep wide accents off the letters beside i and l
            x0, _, x1, _ = m.p.bounds
            l, r = max(l, 8 - x0), max(r, x1 - w + 8)
        G[c] = (s + m, l, w, r)
    tick = poly((0, ASC), (V * 0.96, ASC), (V * 0.62, ASC - 196), (V * 0.06, ASC - 196))
    for c, base in (("\u010f", "d"), ("\u013e", "l"), ("\u013d", "L"), ("\u0165", "t")):
        s, l, w, r = G[base]
        x = {"L": CV + 110, "t": w - 40}.get(base, w + 52)
        ww = max(w, x + V)
        G[c] = (s + tick.move(x, 0 if base != "L" else CAP - ASC), l, ww, 18 if base != "L" else r)

    # Letters with a stroke through them
    like("\u0111", "d", bar(G["d"][2] * 0.42, 640, G["d"][2] + 52, H * 0.86))
    like("\u0127", "h", bar(-52, 640, G["h"][2] * 0.58, H * 0.86))
    like("\u0167", "t", bar(-4, 268, G["t"][2] - 6, H * 0.86))
    like("\u0110", "D", bar(-62, CAP * 0.515, 262, CH * 0.92))
    G["\u00d0"] = G["\u0110"]
    like("\u0126", "H", bar(-44, CAP * 0.775, G["H"][2] + 44, CH * 0.86))
    like("\u0166", "T", bar(G["T"][2] * 0.2, CAP * 0.44, G["T"][2] * 0.8, CH * 0.9))
    lw = 96 + V / 2
    slash = poly((-lw + V / 2, 262), (lw + V / 2, 388), (lw + V / 2, 388 + H * 1.1), (-lw + V / 2, 262 + H * 1.1))
    G["\u0142"] = (G["l"][0] + slash, 62, V, 62)
    like("\u0141", "L", slash.move(20, 8))
    for c, base, top in (("\u00f8", "o", XH), ("\u00d8", "O", CAP)):
        w = G[base][2]
        t = slant(w, top + 80, V * 0.74)
        like(c, base, poly((-2 - t * 0.2, -40), (t * 0.8 - 2, -40), (w + 2 + t * 0.2, top + 40), (w + 2 - t * 0.8, top + 40)))

    # Joined letters
    a, el, aw, _ = G["a"]
    eb, _, ew, er = G["e"]
    join = aw - V
    put("\u00e6", a + eb.move(join), join + ew, el, er)
    ob, ol, ow, _ = G["o"]
    put("\u0153", ob + eb.move(ow - V * 1.04), ow - V * 1.04 + ew, ol, er)
    Eb, _, Ew, Er = G["E"]
    Ob, Ol, Ow, _ = G["O"]
    x = Ow * 0.56
    put("\u0152", (Ob & rect(-9, -50, x + 9, CAP + 50)) + rect(Ow / 2, 0, x + CV, CH) + rect(Ow / 2, CAP - CH, x + CV, CAP) + Eb.move(x), x + Ew, Ol, Er)
    x = 352 + e * 0.6
    t = slant(x, CAP, CV * 0.96)
    yb = CAP * 0.285
    put("\u00c6", poly((0, 0), (t, 0), (x + 24 + t * 0.35, CAP), (x + 24 - t * 0.65, CAP)) + rect(x + 10, CAP - CH, x + CV, CAP) + Eb.move(x)
        + bar((x + 24) * 0.285 + t * 0.3, yb - 40, x + 20, CH * 0.95), x + Ew, 15, Er)
    i, il, iw, _ = G["i"]
    put("\u0133", i + G["j"][0].move(iw + 2 * il), iw * 2 + 2 * il, il, G["j"][3])
    put("\u0132", G["I"][0] + G["J"][0].move(CV + 100), CV + 100 + G["J"][2], G["I"][1], G["J"][3])
    put("\u0140", G["l"][0] + dot(V + 78 + D / 2, 300, D), V + 78 + D, G["l"][1], 24)
    like("\u013f", "L", dot(CV + 118 + D / 2, CAP * 0.52, D))
    n, nl, nw, nr = G["n"]
    put("\u0149", G["\u2019"][0].move(-20, 0) + n.move(D + 44), D + 44 + nw, 40, nr)
    put("\u014b", n + pen([(nw - V / 2, 120, DOWN), (nw - V / 2, -62, DOWN), (nw - V - 84, DESC + H / 2, LEFT), (nw - V - 118, DESC + H / 2, LEFT)], V, H, 0.66), nw, nl, nr)
    N, Nl, Nw, Nr = G["N"]
    put("\u014a", N + pen([(Nw - CV / 2, 120, DOWN), (Nw - CV / 2, -52, DOWN), (Nw - CV - 90, -190 + CH / 2, LEFT), (Nw - CV - 128, -190 + CH / 2, LEFT)], CV, CH, 0.66), Nw, Nl, Nr)
    k, kl, kw, kr = G["k"]
    put("\u0138", k & rect(-9, -9, kw + 99, XH), kw, kl, kr)
    f, fl, fw, fr = G["f"]
    put("\u017f", f - rect(74 + V, XH - H - 9, fw + 50, XH + 9) - rect(-9, XH - H - 9, 74, XH + 9), fw, fl, fr)

    def sharp(top, w, v, h):
        m = top * 0.545
        return pen([(v / 2, 0, UP), (v / 2, top - 190, UP), (w * 0.49, top - h / 2 + 4, RIGHT), (w - v / 2 - 34, top - 172, DOWN), (w * 0.60, m, LEFT), (w * 0.46, m, LEFT)], v, h) \
            + pen([(w * 0.46, m, RIGHT), (w * 0.58, m, RIGHT), (w - v / 2, m * 0.48, DOWN), (w * 0.54, h / 2 - O, LEFT), (w * 0.36, h / 2 - O, LEFT)], v, h)
    put("\u00df", sharp(ASC, 482 + e, V, H), 482 + e, G["n"][1], G["o"][1] - 4)
    put("\u1e9e", sharp(CAP, 540 + e, CV, CH), 540 + e, G["H"][1], G["O"][1])
    w = 484 + e
    bowl = oval(V * 0.34, -O, w, XH + O) - oval(V + 0.5, H - O, w - V, XH + O - H)
    put("\u00fe", bowl + rect(0, DESC, V, ASC), w, G["p"][1], G["p"][3])
    P, Pl, Pw, Pr = G["P"]
    put("\u00de", (P - rect(-9, CAP - 120, CV, CAP + 9) - rect(-9, -9, CV, CAP)).move(0, -CAP * 0.155) + rect(0, 0, CV, CAP), Pw, Pl, Pr)
    w = 496 + e
    eth = ring(0, -O, w, 476, V, H) + pen([(w * 0.26, ASC - 22, 334), (w - V / 2, 232, DOWN)], V, V * 0.96, 0.62)
    put("\u00f0", eth + poly((w * 0.26, 556), (w * 0.84, 696), (w * 0.84, 696 + H * 0.84), (w * 0.26, 556 + H * 0.84)), w, G["o"][1])

    # --- signs
    small = letters(min(V * 1.5, 158), min(H * 1.5, 126))
    FW = G["0"][1] + G["0"][2] + G["0"][3]

    def mini(c, k=0.6, y=0.0):
        s, l, w, r = small[c]
        return s.map(a=k, d=k, f=y), w * k
    top = CAP * 0.4
    for c, d in zip("\u00b9\u00b2\u00b3\u00aa\u00ba", "123ao"):
        s, w = mini(d, 0.6, top if d in "123" else CAP - XH * 0.6)
        if d in "ao":
            s = s + bar(8, CAP - XH * 0.6 - 92, w - 8, H * 0.72)
        put(c, s, w, 44)
    fs = lambda x: diag(x, 0, x + 300, CAP, V * 0.72)
    for c, a_, b_ in (("\u00bd", "1", "2"), ("\u00bc", "1", "4"), ("\u00be", "3", "4")):
        n_, nw_ = mini(a_, 0.56, CAP * 0.44)
        d_, dw_ = mini(b_, 0.56)
        put(c, n_ + fs(nw_ - 20) + d_.move(nw_ + 196), nw_ + 196 + dw_, 44)
    for c, letter in (("\u00a9", "C"), ("\u00ae", "R")):
        s, w = mini(letter, 0.54, CAP * 0.23)
        put(c, ring(0, -O, 760, CAP + O, H * 0.84, H * 0.84, 0.57) + s.move(380 - w / 2 + (8 if letter == "R" else -4)), 760, 46)
    tm, tw = mini("T", 0.5, CAP * 0.5)
    mm, mw = mini("M", 0.5, CAP * 0.5)
    put("\u2122", tm + mm.move(tw + 44), tw + 44 + mw, 44)

    Cs, Cl, Cw, Cr = G["C"]
    eu = (Cs & rect(Cw * 0.02, -50, Cw + 9, CAP + 50)).map(a=0.86, e=68)
    put("\u20ac", eu + bar(0, CAP * 0.585, 400, CH * 0.82) + bar(0, CAP * 0.415, 372, CH * 0.82), 68 + Cw * 0.86, 24, 26)
    w = 500 + e
    put("\u00a3", pen([(w - V * 0.62, CAP * 0.735, UP), (w * 0.58, CAP + O - H / 2, LEFT), (w * 0.27, CAP * 0.70, DOWN), (w * 0.27, CAP * 0.34, DOWN), (V * 0.72, H * 0.7, 222)], V, H)
        + rect(4, 0, w, CH) + bar(0, CAP * 0.42, w * 0.74, CH * 0.86), w, (FW - w) / 2)
    Y, Yl, Yw, Yr = G["Y"]
    put("\u00a5", Y + bar(Yw * 0.16, CAP * 0.335, Yw * 0.84, CH * 0.82) + bar(Yw * 0.16, CAP * 0.155, Yw * 0.84, CH * 0.82), Yw, Yl, Yr)
    c_, cl, cw, cr = G["c"]
    put("\u00a2", c_ + rect(cw / 2 - H * 0.44, -96, cw / 2 + H * 0.44, 30) + rect(cw / 2 - H * 0.44, XH - 30, cw / 2 + H * 0.44, XH + 96), cw, 62)
    w = 436 + e
    s1 = G["s"][0].map(a=0.94, d=0.86)
    put("\u00a7", s1.move(0, CAP + O - XH * 0.86 - 9) + s1.move(0, -O * 2 - 150), G["s"][2] * 0.94, 52)
    put("\u00b6", (oval(0, CAP * 0.42, 420, CAP, 0.6) & rect(-9, 0, 250, CAP + 9)) + rect(240, -90, 240 + H * 0.9, CAP) + rect(240, CAP - H * 0.9, 480, CAP) + rect(480 - H * 0.9, -90, 480, CAP), 480, 48, 70)
    dag = rect(150 - V / 2 + 40, -90, 150 + V / 2 + 40, CAP)
    put("\u2020", dag + bar(0, CAP * 0.68, 380, H), 380, 48)
    put("\u2021", dag + bar(0, CAP * 0.68, 380, H) + bar(0, CAP * 0.20, 380, H), 380, 48)
    u, ul, uw, ur = G["u"]
    put("\u00b5", u + rect(0, DESC, V, XH), uw, ul, ur)
    put("\u00a1", G["!"][0].turn(G["!"][2], XH), G["!"][2], G["!"][1])
    put("\u00bf", G["?"][0].turn(G["?"][2], XH), G["?"][2], 46)
    put("\u00a6", G["|"][0] - rect(-9, 230, V + 9, 340), G["|"][2], G["|"][1])
    mw, y = 478, CAP * 0.475
    put("\u2212", bar(0, y, mw, H), mw, 68)
    put("\u00f7", bar(0, y, mw, H) + dot(mw / 2, y + 186, D) + dot(mw / 2, y - 186, D), mw, 68)
    plus = bar(0, y + 50, mw, H) + rect(mw / 2 - H * .52, y + 50 - 200, mw / 2 + H * .52, y + 50 + 200)
    put("\u00b1", plus + bar(0, H / 2, mw, H), mw, 68)
    put("\u00ac", bar(0, y + 60, mw, H) + rect(mw - H, y - 150, mw, y + 60), mw, 68)
    eq = G["="][0]
    put("\u2260", eq + diag(90, y - 250, 290, y + 250, H), mw, 68)
    tl = G["~"][0]
    put("\u2248", tl.move(0, 100) + tl.move(0, -100), 478, 64)
    for c, b in (("\u2264", "<"), ("\u2265", ">")):
        s, l, w, r = G[b]
        put(c, s.map(d=0.86, f=132) + bar(0, H / 2, w, H), w, l)
    g, t = 176, V * 0.94
    one = poly((0, 250), (g - t * 0.2, 462), (g - t * 0.2 + t * 1.18, 462), (t * 1.18, 250), (g - t * 0.2 + t * 1.18, 38), (g - t * 0.2, 38))
    gw = g - t * 0.2 + t * 1.18
    two = one + one.move(gw * 0.5 + 92)
    put("\u2039", one, gw, 48)
    put("\u203a", one.flip(gw), gw, 48)
    put("\u00ab", two, gw * 1.5 + 92, 48)
    put("\u00bb", two.flip(gw * 1.5 + 92), gw * 1.5 + 92, 48)
    cm = G[","]
    put("\u201a", cm[0], cm[2], 58)
    put("\u201e", cm[0] + cm[0].move(cm[2] + 62), cm[2] * 2 + 62, 58)
    pc, _, pw, _ = G["%"]
    pr = ring(0, 0, 268 + e * .5, 348, V * 0.86, H * 0.86)
    put("\u2030", pc + pr.move(pw + 52, -O), pw + 52 + 268 + e * .5, 44)
    ar = G["\u2192"]
    c0, s0 = 0, 1
    upa = ar[0].map(a=c0, b=s0, c=-s0, d=c0, e=226 + y, f=CAP / 2 - 293)
    put("\u2191", upa, 452, 62)
    put("\u2193", upa.map(d=-1, f=CAP), 452, 62)
    for c, m in (("\u00b4", "\u0301"), ("\u00a8", "\u0308"), ("\u00af", "\u0304"), ("\u02c6", "\u0302"), ("\u02dc", "\u0303"), ("\u02c7", "\u030c"), ("\u02d8", "\u0306"),
                 ("\u02d9", "\u0307"), ("\u02da", "\u030a"), ("\u02dd", "\u030b"), ("\u00b8", "\u0327"), ("\u02db", "\u0328")):
        s = marks.get(m) or below[m]
        x0, _, x1, _ = s.p.bounds
        put(c, s.move(-x0), x1 - x0, 60)
    space = G[" "][3]
    for c, w in (("\u00a0", space), ("\u202f", space * 0.6), ("\u2009", space * 0.6)):
        G[c] = (Shape(), 0, 0, w)
    put("\u00ad", *(G["-"][0], G["-"][2], G["-"][1]))


KERN = {}
def kern(lefts, rights, amount):
    for l in lefts:
        for r in rights:
            KERN[l, r] = amount
kern("A", "TVY", -62); kern("A", "W", -40); kern("TVY", "A", -62); kern("W", "A", -40)
kern("T", "acdegoqs", -74); kern("T", "mnpru", -52); kern("T", "vwxyz", -46); kern("T", "OCGQ", -14)
kern("V", "acdegoqs", -38); kern("W", "acdegoqs", -24); kern("Y", "acdegoqs", -66); kern("Y", "mnpru", -42)
kern("VWY", "mnpru", -24); kern("Y", "OCGQ", -20)
kern("L", "TVY", -80); kern("L", "W", -56); kern("L", "vwy", -30); kern("P", "A", -56); kern("F", "A", -50)
kern("TVWYPF", ".,", -96); kern("rvwy", ".,", -58); kern("r", "acdegoq", -12); kern("K", "OCGQov", -18)
kern("vwy", "acdegoq", -9); kern("acdegoq", "vwy", -7); kern("R", "TVY", -14); kern("DO", "TVYA", -16); kern("f", ".,", -40)
kern("A", "vwy", -16); kern("kx", "acdegoq", -14)

# name: (weight, stem thickness, crossbar thickness)
WEIGHTS = {"Light": (300, 66, 59), "Regular": (400, 90, 78), "Medium": (500, 106, 89), "SemiBold": (600, 124, 102), "Bold": (700, 144, 115)}


def name_of(c):
    from fontTools.agl import UV2AGL
    return UV2AGL.get(ord(c), "uni%04X" % ord(c))


def build(style):
    weight, V, H = WEIGHTS[style]
    glyphs, metrics, cmap = {".notdef": TTGlyphPen(None).glyph()}, {".notdef": (1000, 0)}, {}
    chars = letters(V, H)
    extend(chars, V, H)
    for c, (shape, l, w, r) in sorted(chars.items()):
        path = pathops.Path(shape.map(a=2, d=2, e=l * 2).p)
        path.simplify(fix_winding=True, clockwise=True)
        gp = TTGlyphPen(None)
        path.draw(Cu2QuPen(gp, 0.8))
        name = name_of(c)
        g = glyphs[name] = gp.glyph()
        if g.numberOfContours:
            g.recalcBounds(None)
        metrics[name] = (round((l + w + r) * 2), getattr(g, "xMin", 0))
        cmap[ord(c)] = name
    fb = FontBuilder(2000, isTTF=True)
    fb.setupGlyphOrder(list(glyphs))
    fb.setupCharacterMap(cmap)
    fb.setupGlyf(glyphs)
    fb.setupHorizontalMetrics(metrics)
    fb.setupHorizontalHeader(ascent=1950, descent=-510)
    # Programs that know only regular and bold see the other weights as families of their own.
    plain = style in ("Regular", "Bold")
    names = {"familyName": "Reimei Sans" if plain else f"Reimei Sans {style}", "styleName": style if plain else "Regular",
             "fullName": f"Reimei Sans {style}", "psName": f"ReimeiSans-{style}", "uniqueFontIdentifier": f"ReimeiSans-{style}-1.1",
             "version": "Version 1.1", "copyright": "Drawn for Reimei OS"}
    if not plain:
        names |= {"typographicFamily": "Reimei Sans", "typographicSubfamily": style}
    fb.setupNameTable(names)
    fb.setupOS2(version=4, sTypoAscender=1950, sTypoDescender=-510, sTypoLineGap=0, usWinAscent=1950, usWinDescent=510, sxHeight=XH * 2, sCapHeight=CAP * 2,
                usWeightClass=weight, fsSelection=0x80 | (0x20 if style == "Bold" else 0x40), achVendID="RMEI")
    fb.setupPost(underlinePosition=-220, underlineThickness=round(H * 1.5))
    fb.font["head"].macStyle = 1 if style == "Bold" else 0
    fb.font["OS/2"].recalcUnicodeRanges(fb.font)
    fb.font["OS/2"].recalcCodePageRanges(fb.font)
    fb.font["OS/2"].recalcAvgCharWidth(fb.font)
    # Accented letters are spaced like the plain letter.
    plain_of = {}
    for c in chars:
        plain_of.setdefault(unicodedata.normalize("NFD", c)[0], []).append(c)
    rules = {}
    for (a, b), v in KERN.items():
        rules.setdefault((a, v), []).append(b)
    group = lambda cs: "[" + " ".join(sorted({name_of(x) for c in cs for x in plain_of.get(c, [])})) + "]"
    fea = "".join(f"  pos {group([a])} {group(bs)} {v * 2};\n" for (a, v), bs in rules.items())
    fb.addOpenTypeFeatures("languagesystem DFLT dflt;\nlanguagesystem latn dflt;\nfeature kern {\n" + fea + "} kern;")
    fb.font["head"].created = fb.font["head"].modified = 3881433600  # same input, same file
    fb.font.recalcTimestamp = False
    OUT.mkdir(parents=True, exist_ok=True)
    fb.save(OUT / f"ReimeiSans-{style}.ttf")
    print(f"{style}: {len(chars)} characters")


if __name__ == "__main__":
    for style in WEIGHTS:
        build(style)
