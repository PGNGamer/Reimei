#!/usr/bin/env python3
"""Draw Reimei Sans, the system font, and write it out.

  python3 tools/make-font.py      (needs fonttools and skia-pathops)

Every letter is drawn by the code below, from stems, rings and pen strokes; no
other font's outlines are read. Two weights come from the same drawings.

  sdk/assets/sans-{regular,semibold}.bin   what programs draw text with (sdk/src/font.rs)
  ../branding/fonts/ReimeiSans-*.ttf       the same letters as ordinary font files

Units: 1000 to the em while drawing, 2000 in the files. y = 0 is the baseline.
"""
import math, pathlib, struct
import pathops
from fontTools.fontBuilder import FontBuilder
from fontTools.pens.cu2quPen import Cu2QuPen
from fontTools.pens.recordingPen import DecomposingRecordingPen
from fontTools.pens.ttGlyphPen import TTGlyphPen

here = pathlib.Path(__file__).resolve().parent.parent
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

WEIGHTS = {"regular": ("Regular", 400, 90, 78), "semibold": ("SemiBold", 600, 124, 102)}


def name_of(c):
    from fontTools.agl import UV2AGL
    return UV2AGL.get(ord(c), "uni%04X" % ord(c))


def build(key):
    style, weight, V, H = WEIGHTS[key]
    glyphs, metrics = {".notdef": TTGlyphPen(None).glyph()}, {".notdef": (1000, 0)}
    table, blob = [], bytearray()
    cmap = {}
    for c, (shape, l, w, r) in sorted(letters(V, H).items()):
        adv = round((l + w + r) * 2)
        path = pathops.Path(shape.map(a=2, d=2, e=l * 2).p)
        path.simplify(fix_winding=True, clockwise=True)
        gp = TTGlyphPen(None)
        path.draw(Cu2QuPen(gp, 0.8))
        name = name_of(c)
        g = glyphs[name] = gp.glyph()
        g.recalcBounds(None) if g.numberOfContours else None
        metrics[name] = (adv, getattr(g, "xMin", 0))
        cmap[ord(c)] = name
        # The program format: contours of quadratic curves, all points explicit.
        rec = DecomposingRecordingPen({})
        g.draw(rec, None) if g.numberOfContours else None
        start = len(blob)
        contours, cur = [], None
        for op, pts in rec.value:
            if op == "moveTo":
                cur = [pts[0]]
                contours.append(cur)
            elif op == "lineTo":
                cur += [pts[0], pts[0]]
            elif op == "qCurveTo":
                off, end = list(pts[:-1]), pts[-1]
                if end is None:
                    raise SystemExit(f"{c}: contour without an on-curve point")
                for i, o in enumerate(off):
                    nxt = end if i == len(off) - 1 else ((o[0] + off[i + 1][0]) / 2, (o[1] + off[i + 1][1]) / 2)
                    cur += [o, nxt]
        for k in contours:
            if k[-1] != k[0]:
                k += [k[0], k[0]]
            blob += struct.pack("<H", len(k))
            for x, y in k:
                blob += struct.pack("<hh", round(x), round(y))
        table.append((ord(c), adv, start, len(contours)))
    order = list(glyphs)
    fb = FontBuilder(2000, isTTF=True)
    fb.setupGlyphOrder(order)
    fb.setupCharacterMap(cmap)
    fb.setupGlyf(glyphs)
    fb.setupHorizontalMetrics(metrics)
    fb.setupHorizontalHeader(ascent=1900, descent=-480)
    fb.setupNameTable({"familyName": "Reimei Sans", "styleName": style, "fullName": f"Reimei Sans {style}", "psName": f"ReimeiSans-{style}",
                       "uniqueFontIdentifier": f"ReimeiSans-{style}-1.0", "version": "Version 1.0", "copyright": "Drawn for Reimei OS"})
    fb.setupOS2(sTypoAscender=1900, sTypoDescender=-480, sTypoLineGap=0, usWinAscent=1900, usWinDescent=480, sxHeight=XH * 2, sCapHeight=CAP * 2, usWeightClass=weight)
    fb.setupPost()
    byname = {}
    for (a, b), v in KERN.items():
        byname.setdefault(name_of(a), []).append((name_of(b), v * 2))
    fb.addOpenTypeFeatures("feature kern {\n" + "".join(f"  pos {a} {b} {v};\n" for a, l in byname.items() for b, v in l) + "} kern;")
    fb.font["head"].created = fb.font["head"].modified = 3881433600  # same input, same file
    fb.font.recalcTimestamp = False
    ttf = here.parent / "branding" / "fonts" / f"ReimeiSans-{style}.ttf"
    ttf.parent.mkdir(parents=True, exist_ok=True)
    fb.save(ttf)
    # Header: glyph count, kern pair count. Then the glyph table (sorted by
    # character), the kern table (sorted by pair), the outlines.
    data = struct.pack("<HH", len(table), len(KERN))
    for t in table:
        data += struct.pack("<HHIHH", t[0], t[1], t[2], t[3], 0)
    for (a, b), v in sorted(KERN.items(), key=lambda p: (ord(p[0][0]), ord(p[0][1]))):
        data += struct.pack("<HHh", ord(a), ord(b), v * 2)
    data += blob
    (here / "sdk" / "assets" / f"sans-{key}.bin").write_bytes(data)
    print(f"{style}: {len(table)} characters, {len(data)} bytes for programs")


if __name__ == "__main__":
    for key in WEIGHTS:
        build(key)
