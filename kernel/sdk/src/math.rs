//! The few maths functions a game needs that Rust's core library leaves out.
use core::arch::x86_64::{_mm_cvtss_f32, _mm_set_ss, _mm_sqrt_ss};

pub const PI: f32 = core::f32::consts::PI;

#[inline]
pub fn sqrt(x: f32) -> f32 {
    unsafe { _mm_cvtss_f32(_mm_sqrt_ss(_mm_set_ss(x))) }
}
#[inline]
pub fn floor(x: f32) -> f32 {
    let t = x as i32 as f32;
    if t > x {
        t - 1.0
    } else {
        t
    }
}
#[inline]
pub fn abs(x: f32) -> f32 {
    f32::from_bits(x.to_bits() & 0x7FFF_FFFF)
}
/// Sine, accurate to about 1e-4.
pub fn sin(x: f32) -> f32 {
    let mut x = x - floor(x / (2.0 * PI) + 0.5) * 2.0 * PI; // into -pi..pi
    if x > PI / 2.0 {
        x = PI - x;
    } else if x < -PI / 2.0 {
        x = -PI - x;
    }
    let x2 = x * x;
    x * (1.0 + x2 * (-1.0 / 6.0 + x2 * (1.0 / 120.0 + x2 * (-1.0 / 5040.0 + x2 / 362_880.0))))
}
pub fn cos(x: f32) -> f32 {
    sin(x + PI / 2.0)
}
