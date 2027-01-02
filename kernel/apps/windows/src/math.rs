//! C's maths functions, on the processor's 80-bit floating-point unit, which
//! has sine, arctangent, logarithm and power of two built in. Working in 80
//! bits and rounding once at the end keeps results right to the last place or
//! next to it.
use crate::api;
use core::arch::asm;

macro_rules! x87 {
    ($x:expr, $($code:literal),*) => {{
        let mut v: f64 = $x;
        asm!("fld qword ptr [{p}]", $($code,)* "fstp qword ptr [{p}]", p = in(reg) &mut v, out("ax") _,
            out("st(0)") _, out("st(1)") _, out("st(2)") _, out("st(3)") _, out("st(4)") _, out("st(5)") _, out("st(6)") _, out("st(7)") _);
        v
    }};
}
macro_rules! x87_2 {
    ($x:expr, $y:expr, $($code:literal),*) => {{
        let mut v: f64 = $x;
        let w: f64 = $y;
        asm!("fld qword ptr [{p}]", "fld qword ptr [{q}]", $($code,)* "fstp qword ptr [{p}]", p = in(reg) &mut v, q = in(reg) &w, out("ax") _,
            out("st(0)") _, out("st(1)") _, out("st(2)") _, out("st(3)") _, out("st(4)") _, out("st(5)") _, out("st(6)") _, out("st(7)") _);
        v
    }};
}
/// Bring an angle into the range the processor takes.
unsafe fn reduce(x: f64) -> f64 {
    if abs64(x) < 1e15 {
        x
    } else {
        // fldpi doubled, then the exact remainder, as often as it takes
        x87!(x, "fldpi", "fadd st(0), st(0)", "fxch", "2:", "fprem", "fnstsw ax", "test ax, 0x400", "jnz 2b", "fstp st(1)")
    }
}
pub fn abs64(x: f64) -> f64 {
    f64::from_bits(x.to_bits() & !(1 << 63))
}
unsafe fn round_mode(x: f64, mode: u16) -> f64 {
    if !(abs64(x) < 4503599627370496.0) {
        return x; // already whole, or not a number
    }
    let mut v = x;
    let (mut old, mut new) = (0u16, 0u16);
    asm!("fnstcw [{o}]", "mov ax, [{o}]", "and ax, 0xF3FF", "or ax, {m:x}", "mov [{n}], ax", "fld qword ptr [{p}]", "fldcw [{n}]", "frndint",
        "fldcw [{o}]", "fstp qword ptr [{p}]", p = in(reg) &mut v, o = in(reg) &mut old, n = in(reg) &mut new, m = in(reg) mode, out("ax") _, out("st(0)") _, out("st(7)") _);
    if v == 0.0 { v.copysign64(x) } else { v }
}
trait Sign { fn copysign64(self, s: f64) -> f64; }
impl Sign for f64 {
    fn copysign64(self, s: f64) -> f64 {
        f64::from_bits(self.to_bits() & !(1 << 63) | s.to_bits() & 1 << 63)
    }
}
pub unsafe fn floor64(x: f64) -> f64 { round_mode(x, 0x400) }
pub unsafe fn ceil64(x: f64) -> f64 { round_mode(x, 0x800) }
unsafe fn trunc64(x: f64) -> f64 { round_mode(x, 0xC00) }
pub unsafe fn sqrt64(x: f64) -> f64 {
    let r: f64;
    asm!("sqrtsd {r}, {x}", r = out(xmm_reg) r, x = in(xmm_reg) x, options(nomem, nostack));
    r
}
unsafe fn log2x(x: f64, unit: u8) -> f64 {
    if x == 0.0 { return f64::NEG_INFINITY; }
    if x < 0.0 || x.is_nan() { return f64::NAN; }
    match unit {
        0 => x87!(x, "fldln2", "fxch", "fyl2x"),
        1 => x87!(x, "fldlg2", "fxch", "fyl2x"),
        _ => x87!(x, "fld1", "fxch", "fyl2x"),
    }
}
/// 2 to the power on top of the stack: whole part by scaling, rest by f2xm1.
unsafe fn exp64(x: f64) -> f64 {
    if x.is_nan() { return x; }
    if x > 710.0 { return f64::INFINITY; }
    if x < -746.0 { return 0.0; }
    // Split x = n*ln2 + r with ln2 in two parts, so that no digits are lost.
    x87!(x, "fldl2e", "fmul st(0), st(1)", "frndint", "fld st(0)", "fldln2", "fmulp st(1), st(0)", "fsubp st(2), st(0)", "fxch",
        "fldl2e", "fmulp st(1), st(0)", "f2xm1", "fld1", "faddp st(1), st(0)", "fscale", "fstp st(1)")
}
unsafe fn pow64(x: f64, y: f64) -> f64 {
    if y == 0.0 || x == 1.0 { return 1.0; }
    if x.is_nan() || y.is_nan() { return f64::NAN; }
    let whole = trunc64(y) == y;
    let odd = whole && abs64(y) < 9007199254740992.0 && (y as i64) & 1 != 0;
    let sign = if odd && x.is_sign_negative() { -1.0 } else { 1.0 };
    let a = abs64(x);
    if a == 0.0 { return sign * if y < 0.0 { f64::INFINITY } else { 0.0 }; }
    if y.is_infinite() {
        return if a == 1.0 { 1.0 } else if (a > 1.0) == (y > 0.0) { f64::INFINITY } else { 0.0 };
    }
    if a.is_infinite() { return sign * if y > 0.0 { f64::INFINITY } else { 0.0 }; }
    if x < 0.0 && !whole { return f64::NAN; }
    if whole && abs64(y) <= 64.0 {
        // Small whole powers by multiplying, in 80 bits, are exact where they can be.
        let n = abs64(y) as u32;
        let mut r: f64 = 1.0;
        asm!("fld qword ptr [{b}]", "fld1", "2:", "test {n:e}, 1", "jz 3f", "fmul st(0), st(1)", "3:", "fxch", "fmul st(0), st(0)", "fxch",
            "shr {n:e}, 1", "jnz 2b", "test {neg:e}, {neg:e}", "jz 4f", "fld1", "fdivrp st(1), st(0)", "4:", "fstp qword ptr [{r}]", "fstp st(0)",
            b = in(reg) &a, r = in(reg) &mut r, n = inout(reg) n => _, neg = in(reg) (y < 0.0) as u32,
            out("st(0)") _, out("st(1)") _, out("st(2)") _, out("st(7)") _);
        return sign * r;
    }
    let l = y * log2x(a, 2);
    if l > 1025.0 { return sign * f64::INFINITY; }
    if l < -1080.0 { return sign * 0.0; }
    sign * x87_2!(y, a, "fyl2x", "fld st(0)", "frndint", "fsub st(1), st(0)", "fxch", "f2xm1", "fld1", "faddp st(1), st(0)", "fscale", "fstp st(1)")
}
unsafe fn atan2_64(y: f64, x: f64) -> f64 { x87_2!(y, x, "fpatan") }
unsafe fn fmod64(x: f64, y: f64) -> f64 {
    if y == 0.0 || x.is_infinite() || x.is_nan() || y.is_nan() { return f64::NAN; }
    x87_2!(y, x, "2:", "fprem", "fnstsw ax", "test ax, 0x400", "jnz 2b", "fstp st(1)")
}
unsafe fn tan64(x: f64) -> f64 { let x = reduce(x); x87!(x, "fptan", "fstp st(0)") }
unsafe fn sin64(x: f64) -> f64 { let x = reduce(x); x87!(x, "fsin") }
unsafe fn cos64(x: f64) -> f64 { let x = reduce(x); x87!(x, "fcos") }
unsafe fn round64(x: f64) -> f64 {
    let t = trunc64(x);
    if abs64(x - t) >= 0.5 { t + 1f64.copysign64(x) } else { t }
}
pub unsafe fn scale(x: f64, n: i32) -> f64 { x87_2!(n as f64, x, "fscale", "fstp st(1)") }
pub fn split(x: f64) -> (f64, i32) {
    if x == 0.0 || x.is_nan() || x.is_infinite() { return (x, 0); }
    let (x, extra) = if x.to_bits() >> 52 & 0x7FF == 0 { (x * 18446744073709551616.0, -64) } else { (x, 0) };
    let b = x.to_bits();
    (f64::from_bits(b & !(0x7FF << 52) | 1022 << 52), (b >> 52 & 0x7FF) as i32 - 1022 + extra)
}
unsafe fn expm1_64(x: f64) -> f64 {
    if abs64(x) < 0.3 { x87!(x, "fldl2e", "fmulp st(1), st(0)", "f2xm1") } else { exp64(x) - 1.0 }
}
unsafe fn log1p_64(x: f64) -> f64 {
    if abs64(x) < 0.29 { x87!(x, "fldln2", "fxch", "fyl2xp1") } else { log2x(1.0 + x, 0) }
}
unsafe fn sinh64(x: f64) -> f64 {
    let a = abs64(x);
    let v = if a > 30.0 { exp64(a - core::f64::consts::LN_2) } else { let e = expm1_64(a); (e + e / (e + 1.0)) / 2.0 };
    v.copysign64(x)
}
unsafe fn cosh64(x: f64) -> f64 {
    let a = abs64(x);
    if a > 30.0 { exp64(a - core::f64::consts::LN_2) } else { let e = exp64(a); (e + 1.0 / e) / 2.0 }
}
unsafe fn tanh64(x: f64) -> f64 {
    if abs64(x) > 22.0 { return 1f64.copysign64(x); }
    let e = expm1_64(2.0 * x);
    e / (e + 2.0)
}
unsafe fn cbrt64(x: f64) -> f64 { if x == 0.0 || x.is_infinite() { x } else { let g = pow64(abs64(x), 1.0 / 3.0); let g = g - (g * g * g - abs64(x)) / (3.0 * g * g); g.copysign64(x) } }

macro_rules! both {
    ($($d:ident $f:ident $g:ident;)*) => {
        api! {
            $($d(x: f64) -> f64 { $g(x) } $f(x: f32) -> f32 { $g(x as f64) as f32 })*
            pow(x: f64, y: f64) -> f64 { pow64(x, y) }
            powf(x: f32, y: f32) -> f32 { pow64(x as f64, y as f64) as f32 }
            atan2(y: f64, x: f64) -> f64 { atan2_64(y, x) }
            atan2f(y: f32, x: f32) -> f32 { atan2_64(y as f64, x as f64) as f32 }
            fmod(x: f64, y: f64) -> f64 { fmod64(x, y) }
            fmodf(x: f32, y: f32) -> f32 { fmod64(x as f64, y as f64) as f32 }
            hypot(x: f64, y: f64) -> f64 { sqrt64(x * x + y * y) }
            hypotf(x: f32, y: f32) -> f32 { let (x, y) = (x as f64, y as f64); sqrt64(x * x + y * y) as f32 }
            _hypot(x: f64, y: f64) -> f64 { sqrt64(x * x + y * y) }
            _hypotf(x: f32, y: f32) -> f32 { let (x, y) = (x as f64, y as f64); sqrt64(x * x + y * y) as f32 }
            copysign(x: f64, y: f64) -> f64 { x.copysign64(y) }
            _copysign(x: f64, y: f64) -> f64 { x.copysign64(y) }
            copysignf(x: f32, y: f32) -> f32 { (x as f64).copysign64(y as f64) as f32 }
            fmax(x: f64, y: f64) -> f64 { x.max(y) }
            fmaxf(x: f32, y: f32) -> f32 { x.max(y) }
            fmin(x: f64, y: f64) -> f64 { x.min(y) }
            fminf(x: f32, y: f32) -> f32 { x.min(y) }
            ldexp(x: f64, n: i32) -> f64 { scale(x, n) }
            ldexpf(x: f32, n: i32) -> f32 { scale(x as f64, n) as f32 }
            scalbn(x: f64, n: i32) -> f64 { scale(x, n) }
            frexp(x: f64, e: *mut i32) -> f64 { let r = split(x); *e = r.1; r.0 }
            frexpf(x: f32, e: *mut i32) -> f32 { let r = split(x as f64); *e = r.1; r.0 as f32 }
            modf(x: f64, w: *mut f64) -> f64 { let t = trunc64(x); *w = t; if x.is_infinite() { 0.0 } else { (x - t).copysign64(x) } }
            modff(x: f32, w: *mut f32) -> f32 { let t = trunc64(x as f64); *w = t as f32; if x.is_infinite() { 0.0 } else { (x as f64 - t) as f32 } }
            lround(x: f64) -> i32 { round64(x) as i32 }
            lroundf(x: f32) -> i32 { round64(x as f64) as i32 }
            llround(x: f64) -> i64 { round64(x) as i64 }
            lrint(x: f64) -> i32 { round_mode(x, 0) as i32 }
            lrintf(x: f32) -> i32 { round_mode(x as f64, 0) as i32 }
            _isnan(x: f64) -> i32 { x.is_nan() as i32 }
            _finite(x: f64) -> i32 { x.is_finite() as i32 }
            _fpclass(x: f64) -> i32 {
                let n = x.is_sign_negative();
                if x.is_nan() { 2 } else if x.is_infinite() { if n { 4 } else { 0x200 } } else if x == 0.0 { if n { 0x20 } else { 0x40 } }
                else if x.is_normal() { if n { 8 } else { 0x100 } } else if n { 0x10 } else { 0x80 }
            }
            _dclass(x: f64) -> i16 { if x.is_nan() { 2 } else if x.is_infinite() { 1 } else if x == 0.0 { 0 } else if x.is_normal() { -1 } else { -2 } }
            _fdclass(x: f32) -> i16 { if x.is_nan() { 2 } else if x.is_infinite() { 1 } else if x == 0.0 { 0 } else if x.is_normal() { -1 } else { -2 } }
            _dsign(x: f64) -> i32 { x.is_sign_negative() as i32 }
            _fdsign(x: f32) -> i32 { x.is_sign_negative() as i32 }
        }
    };
}
unsafe fn log_e(x: f64) -> f64 { log2x(x, 0) }
unsafe fn log_10(x: f64) -> f64 { log2x(x, 1) }
unsafe fn log_2(x: f64) -> f64 { log2x(x, 2) }
unsafe fn exp_2(x: f64) -> f64 { pow64(2.0, x) }
unsafe fn atan64(x: f64) -> f64 { atan2_64(x, 1.0) }
unsafe fn asin64(x: f64) -> f64 { if abs64(x) > 1.0 { f64::NAN } else { atan2_64(x, sqrt64((1.0 - x) * (1.0 + x))) } }
unsafe fn acos64(x: f64) -> f64 { if abs64(x) > 1.0 { f64::NAN } else { atan2_64(sqrt64((1.0 - x) * (1.0 + x)), x) } }
unsafe fn fabs64(x: f64) -> f64 { abs64(x) }
unsafe fn rint64(x: f64) -> f64 { round_mode(x, 0) }
both! {
    sin sinf sin64; cos cosf cos64; tan tanf tan64; asin asinf asin64; acos acosf acos64; atan atanf atan64;
    sinh sinhf sinh64; cosh coshf cosh64; tanh tanhf tanh64; exp expf exp64; exp2 exp2f exp_2; expm1 expm1f expm1_64;
    log logf log_e; log10 log10f log_10; log2 log2f log_2; log1p log1pf log1p_64; sqrt sqrtf sqrt64; cbrt cbrtf cbrt64;
    floor floorf floor64; ceil ceilf ceil64; trunc truncf trunc64; round roundf round64; rint rintf rint64;
    nearbyint nearbyintf rint64; fabs fabsf fabs64;
}
