//! `printf` and `scanf`, in all the shapes Windows' C library has.
use crate::stdio;
use crate::util::*;
use crate::{api, math, variadic};
use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;

/// Arguments as they lie in memory, 8 bytes each.
pub struct Args(pub *const u64);
impl Args {
    unsafe fn next(&mut self) -> u64 {
        let v = *self.0;
        self.0 = self.0.add(1);
        v
    }
}

fn digits(mut v: u64, base: u64, upper: bool) -> Vec<u8> {
    let mut s = Vec::new();
    while v > 0 {
        let d = (v % base) as u8;
        s.push(if d < 10 { b'0' + d } else if upper { b'A' + d - 10 } else { b'a' + d - 10 });
        v /= base;
    }
    s.reverse();
    s
}
/// "1.5e3" as Rust writes it, to "1.5e+03".
fn exponent(s: &str) -> String {
    let (m, e) = s.split_once('e').unwrap_or((s, "0"));
    let (sign, e) = e.strip_prefix('-').map_or(('+', e), |e| ('-', e));
    format!("{m}e{sign}{e:0>2}")
}
fn float(v: f64, conv: u8, prec: Option<usize>, alt: bool) -> String {
    let v = math::abs64(v);
    if v.is_nan() {
        return "nan".into();
    }
    if v.is_infinite() {
        return "inf".into();
    }
    let p = prec.unwrap_or(6);
    let mut s = match conv {
        b'f' => format!("{v:.p$}"),
        b'e' => exponent(&format!("{v:.p$e}")),
        b'g' => {
            let p = p.max(1);
            let e = format!("{v:.*e}", p - 1);
            let x: i32 = e.split_once('e').and_then(|x| x.1.parse().ok()).unwrap_or(0);
            let mut s = if x < -4 || x >= p as i32 { e } else { format!("{v:.*}", (p as i32 - 1 - x) as usize) };
            if !alt {
                let (m, e) = s.split_once('e').map_or((s.as_str(), None), |(m, e)| (m, Some(e)));
                let m = if m.contains('.') { m.trim_end_matches('0').trim_end_matches('.') } else { m };
                s = e.map_or(m.into(), |e| format!("{m}e{e}"));
            }
            if s.contains('e') { exponent(&s) } else { s }
        }
        _ => {
            let (m, e) = math::split(v);
            let mut bits = m.to_bits() & ((1 << 52) - 1);
            let mut lead = u64::from(v != 0.0);
            let n = prec.unwrap_or(13).min(13);
            if n < 13 {
                let cut = 52 - n as u32 * 4;
                let all = lead << 52 | bits;
                let all = ((all >> cut) + (all >> (cut - 1) & 1)) << cut;
                lead = all >> 52;
                bits = all & ((1 << 52) - 1);
            }
            let hex = format!("{bits:013x}");
            let hex = if prec.is_some() { &hex[..n] } else { hex.trim_end_matches('0') };
            format!("0x{lead}{}{hex}p{:+}", if hex.is_empty() { "" } else { "." }, if v == 0.0 { 0 } else { e - 1 })
        }
    };
    if alt && p == 0 && !s.contains('.') {
        s.push('.');
    }
    s
}

pub unsafe fn format(out: &mut Vec<u8>, f: &[u8], a: &mut Args, wide: bool) {
    let mut i = 0;
    while i < f.len() {
        if f[i] != b'%' {
            out.push(f[i]);
            i += 1;
            continue;
        }
        i += 1;
        let (mut left, mut plus, mut space, mut alt, mut zero) = (false, false, false, false, false);
        while let Some(c) = f.get(i) {
            match c {
                b'-' => left = true,
                b'+' => plus = true,
                b' ' => space = true,
                b'#' => alt = true,
                b'0' => zero = true,
                _ => break,
            }
            i += 1;
        }
        let mut number = |i: &mut usize| -> i64 {
            if f.get(*i) == Some(&b'*') {
                *i += 1;
                return a.next() as i32 as i64;
            }
            let mut v = 0i64;
            while let Some(d) = f.get(*i).filter(|c| c.is_ascii_digit()) {
                v = (v * 10 + (d - b'0') as i64).min(1 << 20);
                *i += 1;
            }
            v
        };
        let mut width = number(&mut i);
        if width < 0 {
            left = true;
            width = -width;
        }
        let mut prec = None;
        if f.get(i) == Some(&b'.') {
            i += 1;
            prec = usize::try_from(number(&mut i)).ok();
        }
        // Size of a whole number in bytes, and the kind of text.
        let (mut size, mut text_wide) = (4, None);
        loop {
            let rest = &f[i.min(f.len())..];
            let (n, s) = if rest.starts_with(b"I64") { (3, 8) } else if rest.starts_with(b"I32") { (3, 4) } else if rest.starts_with(b"ll") { (2, 8) }
                else if rest.starts_with(b"hh") { (2, 1) } else {
                match rest.first() {
                    Some(b'h') => { text_wide = Some(false); (1, 2) }
                    Some(b'l' | b'w') => { text_wide = Some(true); (1, 4) }
                    Some(b'z' | b't' | b'j' | b'I') => (1, 8),
                    Some(b'L') => (1, size),
                    _ => break,
                }
            };
            i += n;
            size = s;
        }
        let Some(&conv) = f.get(i) else { break };
        i += 1;
        let (mut prefix, body): (&[u8], Vec<u8>) = match conv {
            b'%' => { out.push(b'%'); continue; }
            b'd' | b'i' => {
                let v = a.next();
                let v = match size { 1 => v as i8 as i64, 2 => v as i16 as i64, 4 => v as i32 as i64, _ => v as i64 };
                let mut s = digits(v.unsigned_abs(), 10, false);
                while s.len() < prec.unwrap_or(1) { s.insert(0, b'0'); }
                (if v < 0 { b"-" } else if plus { b"+" } else if space { b" " } else { b"" }, s)
            }
            b'u' | b'x' | b'X' | b'o' | b'b' => {
                let v = a.next();
                let v = match size { 1 => v as u8 as u64, 2 => v as u16 as u64, 4 => v as u32 as u64, _ => v };
                let base = match conv { b'u' => 10, b'o' => 8, b'b' => 2, _ => 16 };
                let mut s = digits(v, base, conv == b'X');
                while s.len() < prec.unwrap_or(1) { s.insert(0, b'0'); }
                if conv == b'o' && alt && s.first() != Some(&b'0') { s.insert(0, b'0'); }
                (if alt && v != 0 { match conv { b'x' => b"0x", b'X' => b"0X", _ => b"" } } else { b"" }, s)
            }
            b'p' => (b"", format!("{:016X}", a.next()).into_bytes()),
            b'n' => {
                let p = a.next() as *mut u32;
                *p = out.len() as u32;
                continue;
            }
            b'c' | b'C' => {
                let v = a.next();
                let w = text_wide.unwrap_or((conv == b'C') != wide);
                if w {
                    let mut b = [0; 4];
                    (b"", char::from_u32(v as u16 as u32).unwrap_or('?').encode_utf8(&mut b).as_bytes().to_vec())
                } else {
                    (b"", alloc::vec![v as u8])
                }
            }
            b's' | b'S' => {
                let p = a.next() as usize;
                let w = text_wide.unwrap_or((conv == b'S') != wide);
                let limit = prec.unwrap_or(usize::MAX);
                if p == 0 {
                    (b"", b"(null)"[..limit.min(6)].to_vec())
                } else if w {
                    let p = p as *const u16;
                    let n = (0..limit).take_while(|&i| *p.add(i) != 0).count();
                    (b"", from_w(wslice(p, n as isize)).into_bytes())
                } else {
                    let p = p as *const u8;
                    let n = (0..limit).take_while(|&i| *p.add(i) != 0).count();
                    (b"", aslice(p, n as isize).to_vec())
                }
            }
            b'f' | b'F' | b'e' | b'E' | b'g' | b'G' | b'a' | b'A' => {
                let v = f64::from_bits(a.next());
                let mut s = float(v, conv.to_ascii_lowercase(), prec, alt).into_bytes();
                if conv.is_ascii_uppercase() { s.make_ascii_uppercase(); }
                if !v.is_finite() { zero = false; }
                prec = None;
                (if v.is_sign_negative() && !v.is_nan() { b"-" } else if plus { b"+" } else if space { b" " } else { b"" }, s)
            }
            c => { out.push(c); continue; }
        };
        if matches!(conv, b's' | b'S' | b'c' | b'C') {
            zero = false;
        } else if prec.is_some() {
            zero = false; // a precision says how many digits there are
        }
        let pad = (width as usize).saturating_sub(prefix.len() + body.len());
        if !left && !zero { out.resize(out.len() + pad, b' '); }
        out.extend_from_slice(prefix);
        prefix = b"";
        let _ = prefix;
        if !left && zero { out.resize(out.len() + pad, b'0'); }
        out.extend_from_slice(&body);
        if left { out.resize(out.len() + pad, b' '); }
    }
}
unsafe fn fmt_a(f: *const u8, a: *const u64) -> Vec<u8> {
    let mut v = Vec::new();
    format(&mut v, aslice(f, -1), &mut Args(a), false);
    v
}
unsafe fn fmt_w(f: *const u16, a: *const u64) -> Vec<u8> {
    let mut v = Vec::new();
    format(&mut v, ws(f).as_bytes(), &mut Args(a), true);
    v
}
/// Store a result. `c99`: cut and return the full length; otherwise -1 if it did not fit.
unsafe fn store_a(v: &[u8], p: *mut u8, cap: usize, c99: bool) -> i32 {
    if p.is_null() || cap == 0 {
        return if c99 || p.is_null() { v.len() as i32 } else { -1 };
    }
    let n = v.len().min(if c99 { cap - 1 } else { cap });
    core::ptr::copy_nonoverlapping(v.as_ptr(), p, n);
    if n < cap { *p.add(n) = 0; }
    if c99 || v.len() <= cap { v.len() as i32 } else { -1 }
}
unsafe fn store_w(v: &[u8], p: *mut u16, cap: usize, c99: bool) -> i32 {
    let w = to_w(&from_a(v));
    if p.is_null() || cap == 0 {
        return if c99 || p.is_null() { w.len() as i32 } else { -1 };
    }
    let n = w.len().min(if c99 { cap - 1 } else { cap });
    core::ptr::copy_nonoverlapping(w.as_ptr(), p, n);
    if n < cap { *p.add(n) = 0; }
    if c99 || w.len() <= cap { w.len() as i32 } else { -1 }
}
/// The checked variants: always end in a zero, -1 if the text was cut.
unsafe fn store_s(v: &[u8], p: *mut u8, cap: usize) -> i32 {
    let r = store_a(v, p, cap, true);
    if r as usize >= cap { -1 } else { r }
}
const NO_CAP: usize = 1 << 40;

// Options of the newer C library.
const LEGACY_NULL: u64 = 1;
const STANDARD_SNPRINTF: u64 = 2;

variadic! {
    printf(a) -> i32 { stdio::put_bytes(stdio::stream(1), &fmt_a(*a as _, a.add(1))) }
    printf_s(a) -> i32 { stdio::put_bytes(stdio::stream(1), &fmt_a(*a as _, a.add(1))) }
    wprintf(a) -> i32 { stdio::put_bytes(stdio::stream(1), &fmt_w(*a as _, a.add(1))) }
    _cprintf(a) -> i32 { stdio::put_bytes(stdio::stream(1), &fmt_a(*a as _, a.add(1))) }
    fprintf(a) -> i32 { stdio::put_bytes(*a as usize, &fmt_a(*a.add(1) as _, a.add(2))) }
    fprintf_s(a) -> i32 { stdio::put_bytes(*a as usize, &fmt_a(*a.add(1) as _, a.add(2))) }
    fwprintf(a) -> i32 { stdio::put_bytes(*a as usize, &fmt_w(*a.add(1) as _, a.add(2))) }
    sprintf(a) -> i32 { store_a(&fmt_a(*a.add(1) as _, a.add(2)), *a as _, NO_CAP, true) }
    sprintf_s(a) -> i32 { store_s(&fmt_a(*a.add(2) as _, a.add(3)), *a as _, *a.add(1) as usize) }
    snprintf(a) -> i32 { store_a(&fmt_a(*a.add(2) as _, a.add(3)), *a as _, *a.add(1) as usize, true) }
    _snprintf(a) -> i32 { store_a(&fmt_a(*a.add(2) as _, a.add(3)), *a as _, *a.add(1) as usize, false) }
    _snprintf_s(a) -> i32 { store_s(&fmt_a(*a.add(3) as _, a.add(4)), *a as _, (*a.add(1) as usize).min((*a.add(2) as usize).saturating_add(1))) }
    _scprintf(a) -> i32 { fmt_a(*a as _, a.add(1)).len() as i32 }
    _scwprintf(a) -> i32 { to_w(&from_a(&fmt_w(*a as _, a.add(1)))).len() as i32 }
    _swprintf(a) -> i32 { store_w(&fmt_w(*a.add(1) as _, a.add(2)), *a as _, NO_CAP, true) }
    swprintf(a) -> i32 { store_w(&fmt_w(*a.add(2) as _, a.add(3)), *a as _, *a.add(1) as usize, true) }
    swprintf_s(a) -> i32 { store_w(&fmt_w(*a.add(2) as _, a.add(3)), *a as _, *a.add(1) as usize, true) }
    _snwprintf(a) -> i32 { store_w(&fmt_w(*a.add(2) as _, a.add(3)), *a as _, *a.add(1) as usize, false) }
    wsprintfA(a) -> i32 { store_a(&fmt_a(*a.add(1) as _, a.add(2)), *a as _, 1024, true) }
    wsprintfW(a) -> i32 { store_w(&fmt_w(*a.add(1) as _, a.add(2)), *a as _, 1024, true) }
    sscanf(a) -> i32 { let s = aslice(*a as _, -1); scan(&mut Text(s, 0), aslice(*a.add(1) as _, -1), &mut Args(a.add(2)), false, false) }
    sscanf_s(a) -> i32 { let s = aslice(*a as _, -1); scan(&mut Text(s, 0), aslice(*a.add(1) as _, -1), &mut Args(a.add(2)), true, false) }
    swscanf(a) -> i32 { let s = ws(*a as _); scan(&mut Text(s.as_bytes(), 0), ws(*a.add(1) as _).as_bytes(), &mut Args(a.add(2)), false, true) }
    fscanf(a) -> i32 { scan(&mut Stream(*a as usize), aslice(*a.add(1) as _, -1), &mut Args(a.add(2)), false, false) }
    fscanf_s(a) -> i32 { scan(&mut Stream(*a as usize), aslice(*a.add(1) as _, -1), &mut Args(a.add(2)), true, false) }
    scanf(a) -> i32 { scan(&mut Stream(stdio::stream(0)), aslice(*a as _, -1), &mut Args(a.add(1)), false, false) }
    scanf_s(a) -> i32 { scan(&mut Stream(stdio::stream(0)), aslice(*a as _, -1), &mut Args(a.add(1)), true, false) }
}
api! {
    vprintf(f: *const u8, a: *const u64) -> i32 { stdio::put_bytes(stdio::stream(1), &fmt_a(f, a)) }
    vwprintf(f: *const u16, a: *const u64) -> i32 { stdio::put_bytes(stdio::stream(1), &fmt_w(f, a)) }
    vfprintf(s: usize, f: *const u8, a: *const u64) -> i32 { stdio::put_bytes(s, &fmt_a(f, a)) }
    vfwprintf(s: usize, f: *const u16, a: *const u64) -> i32 { stdio::put_bytes(s, &fmt_w(f, a)) }
    vsprintf(p: *mut u8, f: *const u8, a: *const u64) -> i32 { store_a(&fmt_a(f, a), p, NO_CAP, true) }
    vsprintf_s(p: *mut u8, n: usize, f: *const u8, a: *const u64) -> i32 { store_s(&fmt_a(f, a), p, n) }
    vsnprintf(p: *mut u8, n: usize, f: *const u8, a: *const u64) -> i32 { store_a(&fmt_a(f, a), p, n, true) }
    _vsnprintf(p: *mut u8, n: usize, f: *const u8, a: *const u64) -> i32 { store_a(&fmt_a(f, a), p, n, false) }
    _vsnprintf_s(p: *mut u8, n: usize, max: usize, f: *const u8, a: *const u64) -> i32 { store_s(&fmt_a(f, a), p, n.min(max.saturating_add(1))) }
    _vscprintf(f: *const u8, a: *const u64) -> i32 { fmt_a(f, a).len() as i32 }
    _vscwprintf(f: *const u16, a: *const u64) -> i32 { to_w(&from_a(&fmt_w(f, a))).len() as i32 }
    _vsnwprintf(p: *mut u16, n: usize, f: *const u16, a: *const u64) -> i32 { store_w(&fmt_w(f, a), p, n, false) }
    vswprintf(p: *mut u16, n: usize, f: *const u16, a: *const u64) -> i32 { store_w(&fmt_w(f, a), p, n, true) }
    vswprintf_s(p: *mut u16, n: usize, f: *const u16, a: *const u64) -> i32 { store_w(&fmt_w(f, a), p, n, true) }
    wvsprintfA(p: *mut u8, f: *const u8, a: *const u64) -> i32 { store_a(&fmt_a(f, a), p, 1024, true) }
    wvsprintfW(p: *mut u16, f: *const u16, a: *const u64) -> i32 { store_w(&fmt_w(f, a), p, 1024, true) }
    __stdio_common_vfprintf(_o: u64, s: usize, f: *const u8, _l: usize, a: *const u64) -> i32 { stdio::put_bytes(s, &fmt_a(f, a)) }
    __stdio_common_vfprintf_s(_o: u64, s: usize, f: *const u8, _l: usize, a: *const u64) -> i32 { stdio::put_bytes(s, &fmt_a(f, a)) }
    __stdio_common_vfwprintf(_o: u64, s: usize, f: *const u16, _l: usize, a: *const u64) -> i32 { stdio::put_bytes(s, &fmt_w(f, a)) }
    __stdio_common_vsprintf(o: u64, p: *mut u8, n: usize, f: *const u8, _l: usize, a: *const u64) -> i32 {
        let v = fmt_a(f, a);
        if o & STANDARD_SNPRINTF != 0 { return store_a(&v, p, n, true); }
        // Without these options: -1 when it does not fit, still ending in zero
        // unless the old behaviour is asked for.
        if o & LEGACY_NULL != 0 { return store_a(&v, p, n, false); }
        if p.is_null() { v.len() as i32 } else { store_s(&v, p, n) }
    }
    __stdio_common_vsprintf_s(_o: u64, p: *mut u8, n: usize, f: *const u8, _l: usize, a: *const u64) -> i32 { store_s(&fmt_a(f, a), p, n) }
    __stdio_common_vsnprintf_s(_o: u64, p: *mut u8, n: usize, max: usize, f: *const u8, _l: usize, a: *const u64) -> i32 {
        store_s(&fmt_a(f, a), p, n.min(max.saturating_add(1)))
    }
    __stdio_common_vswprintf(o: u64, p: *mut u16, n: usize, f: *const u16, _l: usize, a: *const u64) -> i32 {
        let r = store_w(&fmt_w(f, a), p, n, true);
        if o & STANDARD_SNPRINTF == 0 && !p.is_null() && r as usize >= n { -1 } else { r }
    }
    __stdio_common_vswprintf_s(_o: u64, p: *mut u16, n: usize, f: *const u16, _l: usize, a: *const u64) -> i32 { store_w(&fmt_w(f, a), p, n, true) }
    __stdio_common_vsscanf(o: u64, s: *const u8, n: usize, f: *const u8, _l: usize, a: *const u64) -> i32 {
        let len = (0..n).take_while(|&i| *s.add(i) != 0).count();
        scan(&mut Text(aslice(s, len as isize), 0), aslice(f, -1), &mut Args(a), o & 1 != 0, false)
    }
    __stdio_common_vfscanf(o: u64, s: usize, f: *const u8, _l: usize, a: *const u64) -> i32 { scan(&mut Stream(s), aslice(f, -1), &mut Args(a), o & 1 != 0, false) }
    vsscanf(s: *const u8, f: *const u8, a: *const u64) -> i32 { scan(&mut Text(aslice(s, -1), 0), aslice(f, -1), &mut Args(a), false, false) }
    vfscanf(s: usize, f: *const u8, a: *const u64) -> i32 { scan(&mut Stream(s), aslice(f, -1), &mut Args(a), false, false) }
}

pub trait Source {
    unsafe fn next(&mut self) -> Option<u8>;
    unsafe fn back(&mut self, c: u8);
}
pub struct Text<'a>(pub &'a [u8], pub usize);
impl Source for Text<'_> {
    unsafe fn next(&mut self) -> Option<u8> {
        let c = self.0.get(self.1).copied();
        self.1 += usize::from(c.is_some());
        c
    }
    unsafe fn back(&mut self, _: u8) {
        self.1 -= 1;
    }
}
struct Stream(usize);
impl Source for Stream {
    unsafe fn next(&mut self) -> Option<u8> {
        u8::try_from(stdio::getc(self.0)).ok()
    }
    unsafe fn back(&mut self, c: u8) {
        stdio::ungetc(c as i32, self.0);
    }
}
unsafe fn peek(s: &mut dyn Source) -> Option<u8> {
    let c = s.next()?;
    s.back(c);
    Some(c)
}
unsafe fn skip(s: &mut dyn Source) {
    while peek(s).is_some_and(|c| c.is_ascii_whitespace() || c == 11) {
        s.next();
    }
}

/// Read the text of a number as far as it goes.
unsafe fn number(s: &mut dyn Source, width: usize, base: &mut u32, float: bool) -> String {
    let mut t = String::new();
    let mut seen_e = false;
    while t.len() < width {
        let Some(c) = peek(s) else { break };
        let last = t.bytes().last();
        let plain = t.trim_start_matches(['+', '-']);
        let ok = match c {
            b'+' | b'-' => t.is_empty() || (float && last.is_some_and(|l| l | 32 == b'e')),
            b'x' | b'X' if !float => plain == "0" && matches!(*base, 0 | 16),
            b'.' if float => !t.contains('.') && !seen_e,
            b'e' | b'E' if float => !seen_e && plain.bytes().any(|d| d.is_ascii_digit()),
            c if float => c.is_ascii_digit(),
            c => {
                let b = match *base {
                    0 if plain.len() >= 2 && plain.as_bytes()[1] | 32 == b'x' => 16,
                    0 if plain.starts_with('0') => 8,
                    0 => 10,
                    b => b,
                };
                (c as char).is_digit(b)
            }
        };
        if !ok {
            break;
        }
        seen_e |= float && c | 32 == b'e';
        t.push(c as char);
        s.next();
    }
    t
}
/// The value of a number's text, in this base (0: from its prefix).
fn whole(t: &str, base: u32) -> Option<i64> {
    let (neg, t) = t.strip_prefix('-').map_or((false, t.strip_prefix('+').unwrap_or(t)), |t| (true, t));
    let lower = t.to_ascii_lowercase();
    let (t, base) = match lower.strip_prefix("0x") {
        Some(h) if base == 0 || base == 16 => (h, 16),
        _ if base == 0 && lower.len() > 1 && lower.starts_with('0') => (lower.as_str(), 8),
        _ => (lower.as_str(), if base == 0 { 10 } else { base }),
    };
    if t.is_empty() {
        return if lower.starts_with("0x") { Some(0) } else { None };
    }
    let mut v = 0u64;
    for c in t.chars() {
        v = v.saturating_mul(base as u64).saturating_add(c.to_digit(base)? as u64);
    }
    Some(if neg { (v as i64).wrapping_neg() } else { v as i64 })
}
pub unsafe fn scan(s: &mut dyn Source, f: &[u8], a: &mut Args, checked: bool, wide: bool) -> i32 {
    let (mut i, mut got, mut read) = (0, 0, 0usize);
    let _ = &mut read;
    while i < f.len() {
        let c = f[i];
        i += 1;
        if c.is_ascii_whitespace() {
            skip(s);
            continue;
        }
        if c != b'%' || f.get(i) == Some(&b'%') {
            if c == b'%' {
                i += 1;
                skip(s);
            }
            match s.next() {
                Some(x) if x == c => continue,
                Some(x) => {
                    s.back(x);
                    return got;
                }
                None => return if got == 0 { -1 } else { got },
            }
        }
        let drop = f.get(i) == Some(&b'*');
        i += usize::from(drop);
        let mut width = 0;
        while let Some(d) = f.get(i).filter(|c| c.is_ascii_digit()) {
            width = width * 10 + (d - b'0') as usize;
            i += 1;
        }
        let limit = if width == 0 { usize::MAX } else { width };
        let (mut size, mut w) = (4, wide);
        loop {
            let r = &f[i.min(f.len())..];
            let (n, z) = if r.starts_with(b"I64") { (3, 8) } else if r.starts_with(b"ll") { (2, 8) } else if r.starts_with(b"hh") { (2, 1) } else {
                match r.first() {
                    Some(b'h') => { w = false; (1, 2) }
                    Some(b'l') => { w = true; (1, 5) } // 4 for whole numbers, 8 for floating point
                    Some(b'z' | b'j' | b't' | b'L') => (1, 8),
                    _ => break,
                }
            };
            i += n;
            size = z;
        }
        let Some(&conv) = f.get(i) else { break };
        i += 1;
        if !matches!(conv, b'c' | b'[' | b'n') {
            skip(s);
        }
        if conv != b'n' && peek(s).is_none() {
            return if got == 0 { -1 } else { got };
        }
        match conv {
            b'd' | b'u' | b'i' | b'x' | b'X' | b'o' | b'p' => {
                let mut base = match conv { b'd' | b'u' => 10, b'o' => 8, b'i' => 0, _ => 16 };
                let t = number(s, limit, &mut base, false);
                let Some(v) = whole(&t, base) else { return got };
                if !drop {
                    let p = a.next() as usize;
                    match if conv == b'p' { 8 } else { size } {
                        1 => put(p, 0, v as u8),
                        2 => put(p, 0, v as u16),
                        8 => put(p, 0, v),
                        _ => put(p, 0, v as u32),
                    }
                    got += 1;
                }
            }
            b'f' | b'F' | b'e' | b'E' | b'g' | b'G' | b'a' => {
                let t = number(s, limit, &mut 10, true);
                let Ok(v) = t.trim_end_matches(['e', 'E', '+', '-']).parse::<f64>() else { return got };
                if !drop {
                    let p = a.next() as usize;
                    if size >= 5 { put(p, 0, v) } else { put(p, 0, v as f32) }
                    got += 1;
                }
            }
            b's' | b'c' | b'[' => {
                // Which bytes belong to it.
                let mut set = [conv != b'['; 256];
                let mut limit = limit;
                if conv == b's' {
                    for c in [b' ', b'\t', b'\n', b'\r', 11, 12] { set[c as usize] = false; }
                } else if conv == b'c' {
                    limit = width.max(1);
                } else {
                    let not = f.get(i) == Some(&b'^');
                    i += usize::from(not);
                    let start = i;
                    while i < f.len() && (f[i] != b']' || i == start) {
                        if i + 2 < f.len() && f[i + 1] == b'-' && f[i + 2] != b']' {
                            for c in f[i]..=f[i + 2] { set[c as usize] = true; }
                            i += 3;
                        } else {
                            set[f[i] as usize] = true;
                            i += 1;
                        }
                    }
                    i += 1;
                    if not { set.iter_mut().for_each(|b| *b = !*b); }
                }
                let p = if drop { 0 } else { a.next() as usize };
                let cap = if checked && !drop { a.next() as u32 as usize } else { usize::MAX };
                let mut n = 0;
                while n < limit {
                    let Some(c) = s.next() else { break };
                    if !set[c as usize] {
                        s.back(c);
                        break;
                    }
                    if p != 0 {
                        if n + usize::from(conv != b'c') >= cap { put(p, 0, 0u8); return got; }
                        if w { put(p, n * 2, c as u16) } else { put(p, n, c) }
                    }
                    n += 1;
                }
                if n == 0 { return got; }
                if p != 0 {
                    if conv != b'c' { if w { put(p, n * 2, 0u16) } else { put(p, n, 0u8) } }
                    got += 1;
                }
            }
            _ => return got,
        }
    }
    got
}
/// `strtol` and its family: value and how many bytes were used.
pub unsafe fn to_whole(t: &[u8], base: u32) -> (i64, usize, bool) {
    let mut s = Text(t, 0);
    skip(&mut s);
    let mut b = base;
    let n = number(&mut s, usize::MAX, &mut b, false);
    let big = n.trim_start_matches(['+', '-']).len() > 19;
    match whole(&n, base) {
        Some(v) => (v, s.1, big),
        None => (0, 0, false),
    }
}
pub unsafe fn to_float(t: &[u8]) -> (f64, usize) {
    let mut s = Text(t, 0);
    skip(&mut s);
    let rest = &t[s.1..];
    let (sign, word) = match rest.first() {
        Some(b'-') => (-1.0, &rest[1..]),
        Some(b'+') => (1.0, &rest[1..]),
        _ => (1.0, rest),
    };
    for (w, v) in [(&b"infinity"[..], f64::INFINITY), (b"inf", f64::INFINITY), (b"nan", f64::NAN)] {
        if word.len() >= w.len() && word[..w.len()].eq_ignore_ascii_case(w) {
            return (sign * v, s.1 + rest.len() - word.len() + w.len());
        }
    }
    let n = number(&mut s, usize::MAX, &mut 10, true);
    let good = n.trim_end_matches(['e', 'E', '+', '-']);
    match good.parse::<f64>() {
        Ok(v) => (v, s.1 - (n.len() - good.len())),
        Err(_) => (0.0, 0),
    }
}
