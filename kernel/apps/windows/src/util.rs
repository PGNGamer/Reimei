//! Text conversion and raw memory access.
use alloc::string::String;
use alloc::vec::Vec;

pub type H = usize;

#[inline]
pub unsafe fn get<T: Copy>(p: usize, off: usize) -> T {
    ((p + off) as *const T).read_unaligned()
}
#[inline]
pub unsafe fn put<T>(p: usize, off: usize, v: T) {
    ((p + off) as *mut T).write_unaligned(v)
}

pub unsafe fn wlen(p: *const u16) -> usize {
    let mut n = 0;
    while p.add(n).read_unaligned() != 0 {
        n += 1;
    }
    n
}
pub unsafe fn alen(p: *const u8) -> usize {
    let mut n = 0;
    while *p.add(n) != 0 {
        n += 1;
    }
    n
}
pub unsafe fn wslice<'a>(p: *const u16, n: isize) -> &'a [u16] {
    if p.is_null() {
        return &[];
    }
    core::slice::from_raw_parts(p, if n < 0 { wlen(p) } else { n as usize })
}
pub unsafe fn aslice<'a>(p: *const u8, n: isize) -> &'a [u8] {
    if p.is_null() {
        return &[];
    }
    core::slice::from_raw_parts(p, if n < 0 { alen(p) } else { n as usize })
}
pub fn from_w(s: &[u16]) -> String {
    char::decode_utf16(s.iter().copied()).map(|c| c.unwrap_or('\u{FFFD}')).collect()
}
/// Byte text is UTF-8 here (Windows allows that as the system code page).
/// Bytes that are not valid UTF-8 are taken as Western European.
pub fn from_a(s: &[u8]) -> String {
    match core::str::from_utf8(s) {
        Ok(s) => s.into(),
        Err(_) => s.iter().map(|&b| b as char).collect(),
    }
}
pub fn to_w(s: &str) -> Vec<u16> {
    s.encode_utf16().collect()
}
pub unsafe fn ws(p: *const u16) -> String {
    from_w(wslice(p, -1))
}
pub unsafe fn cs(p: *const u8) -> String {
    from_a(aslice(p, -1))
}
/// Copy text out with a zero at the end. Returns the length without the zero,
/// or the room needed (with the zero) if it does not fit, like most of Windows.
pub unsafe fn out_w(s: &str, p: *mut u16, cap: usize) -> u32 {
    let v = to_w(s);
    if v.len() + 1 > cap || p.is_null() {
        return v.len() as u32 + 1;
    }
    core::ptr::copy_nonoverlapping(v.as_ptr(), p, v.len());
    *p.add(v.len()) = 0;
    v.len() as u32
}
pub unsafe fn out_a(s: &str, p: *mut u8, cap: usize) -> u32 {
    if s.len() + 1 > cap || p.is_null() {
        return s.len() as u32 + 1;
    }
    core::ptr::copy_nonoverlapping(s.as_ptr(), p, s.len());
    *p.add(s.len()) = 0;
    s.len() as u32
}
/// Copy as much as fits, always ending in a zero. Returns the length copied.
pub unsafe fn cut_w(s: &str, p: *mut u16, cap: usize) -> i32 {
    if cap == 0 || p.is_null() {
        return 0;
    }
    let v = to_w(s);
    let n = v.len().min(cap - 1);
    core::ptr::copy_nonoverlapping(v.as_ptr(), p, n);
    *p.add(n) = 0;
    n as i32
}
pub unsafe fn cut_a(s: &str, p: *mut u8, cap: usize) -> i32 {
    if cap == 0 || p.is_null() {
        return 0;
    }
    let n = s.len().min(cap - 1);
    core::ptr::copy_nonoverlapping(s.as_ptr(), p, n);
    *p.add(n) = 0;
    n as i32
}
/// A parameter that is either a small number or a pointer to text.
pub fn is_int(p: usize) -> bool {
    p >> 16 == 0
}
pub fn random(out: &mut [u8]) {
    use core::arch::x86_64::{__cpuid, _rdtsc};
    let has = __cpuid(1).ecx & 1 << 30 != 0;
    let mut x = unsafe { _rdtsc() } ^ out.as_ptr() as u64;
    for c in out.chunks_mut(8) {
        let mut v = 0u64;
        let mut ok = 0u8;
        for _ in 0..10 {
            if has && ok == 0 {
                unsafe { core::arch::asm!("rdrand {}", "setc {}", out(reg) v, out(reg_byte) ok) };
            }
        }
        // Without the hardware generator this is fit for games, not for secrets.
        x = x.wrapping_add(unsafe { _rdtsc() }).wrapping_mul(0x9E37_79B9_7F4A_7C15);
        x ^= x >> 29;
        v ^= x;
        let n = c.len();
        c.copy_from_slice(&v.to_le_bytes()[..n]);
    }
}
