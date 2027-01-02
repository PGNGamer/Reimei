//! Reimei Sans, the system font, drawn from its outlines at any size.
//!
//! The outlines come from tools/make-font.py. Each letter is turned into exact
//! per-pixel coverage, so edges are smooth and letters can sit at fractions of
//! a pixel, which keeps their spacing even.
use crate::gfx::Frame;
use crate::math::{floor, sqrt};
use alloc::vec::Vec;

static REGULAR: &[u8] = include_bytes!("../assets/sans-regular.bin");
static SEMIBOLD: &[u8] = include_bytes!("../assets/sans-semibold.bin");
/// Font units in one letter size.
const UNITS: f32 = 2000.0;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Weight {
    Regular,
    Semibold,
}

// File layout: counts of glyphs and kern pairs (u16 each); the glyphs (character
// u16, advance u16, outline offset u32, contour count u16, unused u16); the
// pairs (left u16, right u16, adjustment i16); the outlines. Both tables are
// sorted. A contour is a point count, then a start point and two points (bend,
// end) for each curve.
#[derive(Clone, Copy)]
struct Font(&'static [u8]);
struct Glyph {
    advance: f32,
    outline: usize,
    contours: usize,
}
const GLYPH: usize = 12;
const PAIR: usize = 6;

impl Font {
    fn of(w: Weight) -> Font {
        Font(match w {
            Weight::Regular => REGULAR,
            Weight::Semibold => SEMIBOLD,
        })
    }
    fn u16(self, at: usize) -> usize {
        u16::from_le_bytes([self.0[at], self.0[at + 1]]) as usize
    }
    fn i16(self, at: usize) -> f32 {
        self.u16(at) as u16 as i16 as f32
    }
    fn pairs_at(self) -> usize {
        4 + self.u16(0) * GLYPH
    }
    /// The glyph for a character, or for "?" if the font does not have it.
    fn glyph(self, c: char) -> Glyph {
        let find = |c: u32| search(self.u16(0), |i| (self.u16(4 + i * GLYPH) as u32).cmp(&c));
        let at = 4 + find(c as u32).or_else(|| find('?' as u32)).unwrap_or(0) * GLYPH;
        let outlines = self.pairs_at() + self.u16(2) * PAIR;
        let offset = self.u16(at + 4) | self.u16(at + 6) << 16;
        Glyph { advance: self.u16(at + 2) as f32, outline: outlines + offset, contours: self.u16(at + 8) }
    }
    fn kern(self, l: char, r: char) -> f32 {
        let (base, want) = (self.pairs_at(), (l as u32, r as u32));
        let found = search(self.u16(2), |i| (self.u16(base + i * PAIR) as u32, self.u16(base + i * PAIR + 2) as u32).cmp(&want));
        found.map_or(0.0, |i| self.i16(base + i * PAIR + 4))
    }
}
fn search(n: usize, cmp: impl Fn(usize) -> core::cmp::Ordering) -> Option<usize> {
    let (mut lo, mut hi) = (0, n);
    while lo < hi {
        let mid = (lo + hi) / 2;
        match cmp(mid) {
            core::cmp::Ordering::Equal => return Some(mid),
            core::cmp::Ordering::Less => lo = mid + 1,
            core::cmp::Ordering::Greater => hi = mid,
        }
    }
    None
}

/// Call `f` with each glyph and its position; returns the width of the line.
fn layout(px: f32, weight: Weight, s: &str, mut f: impl FnMut(&Glyph, f32)) -> f32 {
    let font = Font::of(weight);
    let scale = px / UNITS;
    // Small text is set a little wider, large text a little tighter.
    let spacing = ((17.0 - px) * 0.0012).clamp(-0.016, 0.010) * px;
    let (mut x, mut last) = (0.0, None);
    for c in s.chars() {
        if let Some(l) = last {
            x += spacing + font.kern(l, c) * scale;
        }
        let g = font.glyph(c);
        f(&g, x);
        x += g.advance * scale;
        last = Some(c);
    }
    x
}
pub fn width(px: f32, weight: Weight, s: &str) -> i32 {
    (layout(px, weight, s, |_, _| {}) + 0.999) as i32
}

/// Draw a line of text with its baseline at `y`. Returns its width.
pub fn draw(f: &mut Frame, x: f32, y: i32, px: f32, weight: Weight, color: u32, s: &str) -> i32 {
    let font = Font::of(weight);
    let mut cover = Cover { w: 0, h: 0, a: Vec::new() };
    let w = layout(px, weight, s, |g, at| glyph(f, font, g, x + at, y, px / UNITS, color, &mut cover));
    (w + 0.999) as i32
}

#[allow(clippy::too_many_arguments)]
fn glyph(f: &mut Frame, font: Font, g: &Glyph, x: f32, y: i32, scale: f32, color: u32, cover: &mut Cover) {
    // The box the outline fits in. Bend points can lie outside the curve, so it
    // may be slightly too large, never too small.
    let (mut x0, mut y0, mut x1, mut y1) = (f32::MAX, f32::MAX, f32::MIN, f32::MIN);
    each_point(font, g, |_, px, py| {
        (x0, x1) = (x0.min(px), x1.max(px));
        (y0, y1) = (y0.min(py), y1.max(py));
    });
    if g.contours == 0 {
        return;
    }
    let left = floor(x + x0 * scale) as i32;
    let top = y + floor(-y1 * scale) as i32;
    cover.w = (floor(x + x1 * scale) as i32 - left + 3) as usize;
    cover.h = (y + floor(-y0 * scale) as i32 - top + 2) as usize;
    if left + cover.w as i32 <= 0 || left >= f.w as i32 || top + cover.h as i32 <= 0 || top >= f.h as i32 {
        return;
    }
    cover.a.clear();
    cover.a.resize(cover.w * cover.h, 0.0);

    let (ox, oy) = (x - left as f32, (y - top) as f32);
    let (mut from, mut bend) = ((0.0, 0.0), (0.0, 0.0));
    each_point(font, g, |i, px, py| {
        let p = (ox + px * scale, oy - py * scale);
        if i == 0 {
            from = p;
        } else if i % 2 == 1 {
            bend = p;
        } else {
            cover.curve(from, bend, p);
            from = p;
        }
    });

    for row in 0..cover.h {
        let ty = top + row as i32;
        if ty < 0 || ty >= f.h as i32 {
            continue;
        }
        let mut sum = 0.0;
        for col in 0..cover.w {
            sum += cover.a[row * cover.w + col];
            let a = (crate::math::abs(sum).min(1.0) * 255.0 + 0.5) as u32;
            let tx = left + col as i32;
            if a != 0 && tx >= 0 && tx < f.w as i32 {
                f.blend(tx as usize, ty as usize, color, a);
            }
        }
    }
}
fn each_point(font: Font, g: &Glyph, mut f: impl FnMut(usize, f32, f32)) {
    let mut at = g.outline;
    for _ in 0..g.contours {
        let n = font.u16(at);
        for i in 0..n {
            f(i, font.i16(at + 2 + i * 4), font.i16(at + 4 + i * 4));
        }
        at += 2 + n * 4;
    }
}

/// How much of each pixel a shape covers, stored as the change from the pixel
/// to its left, so that an edge only touches the pixels it passes through.
struct Cover {
    w: usize,
    h: usize,
    a: Vec<f32>,
}
type P = (f32, f32);
impl Cover {
    fn curve(&mut self, a: P, b: P, c: P) {
        // Split into enough straight pieces to stay within 1/20 pixel.
        let (dx, dy) = (a.0 - 2.0 * b.0 + c.0, a.1 - 2.0 * b.1 + c.1);
        // A straight edge is stored with its bend at its end.
        let n = if b == c { 1 } else { (sqrt(sqrt(dx * dx + dy * dy) * 5.0) as i32 + 1).min(32) };
        let mut from = a;
        for i in 1..=n {
            let t = i as f32 / n as f32;
            let m = 1.0 - t;
            let at = |a: f32, b: f32, c: f32| m * m * a + 2.0 * m * t * b + t * t * c;
            let to = if i == n { c } else { (at(a.0, b.0, c.0), at(a.1, b.1, c.1)) };
            self.line(from, to);
            from = to;
        }
    }
    fn add(&mut self, row: usize, x: i32, v: f32) {
        if x >= 0 && (x as usize) < self.w {
            self.a[row * self.w + x as usize] += v;
        }
    }
    fn line(&mut self, a: P, b: P) {
        if a.1 == b.1 {
            return;
        }
        let (sign, a, b) = if a.1 < b.1 { (1.0, a, b) } else { (-1.0, b, a) };
        let slope = (b.0 - a.0) / (b.1 - a.1);
        let mut x = a.0;
        let first = a.1.max(0.0) as usize;
        for row in first..self.h {
            let (top, bottom) = (a.1.max(row as f32), b.1.min(row as f32 + 1.0));
            if bottom <= top {
                break;
            }
            let next = x + slope * (bottom - top);
            let d = (bottom - top) * sign;
            let (l, r) = if x < next { (x, next) } else { (next, x) };
            let (li, ri) = (floor(l) as i32, floor(r) as i32);
            if li == ri {
                // Inside one pixel: the part right of the edge is covered.
                let mid = (l + r) / 2.0 - li as f32;
                self.add(row, li, d * (1.0 - mid));
                self.add(row, li + 1, d * mid);
            } else {
                // Across several: add up the area to the right, pixel by pixel.
                let per = d / (r - l);
                let (mut before, mut done) = (0.0, 0.0);
                for c in li..=ri {
                    let (s, e) = (l.max(c as f32), r.min(c as f32 + 1.0));
                    let part = per * (e - s);
                    let area = done + part * (1.0 - ((s + e) / 2.0 - c as f32));
                    self.add(row, c, area - before);
                    before = area;
                    done += part;
                }
                self.add(row, ri + 1, d - before);
            }
            x = next;
        }
    }
}
