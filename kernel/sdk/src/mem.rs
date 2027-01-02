//! Memory copy and fill routines that compiled code calls by name. Normally a
//! system library supplies these; Reimei programs link against none.
use core::arch::asm;
use core::ffi::c_void;

#[no_mangle]
pub unsafe extern "C" fn memcpy(dst: *mut c_void, src: *const c_void, n: usize) -> *mut c_void {
    asm!("rep movsb", inout("rcx") n => _, inout("rdi") dst => _, inout("rsi") src => _,
        options(nostack, preserves_flags));
    dst
}
#[no_mangle]
pub unsafe extern "C" fn memset(dst: *mut c_void, value: i32, n: usize) -> *mut c_void {
    asm!("rep stosb", inout("rcx") n => _, inout("rdi") dst => _, in("al") value as u8,
        options(nostack, preserves_flags));
    dst
}
#[no_mangle]
pub unsafe extern "C" fn memmove(dst: *mut c_void, src: *const c_void, n: usize) -> *mut c_void {
    if (dst as usize).wrapping_sub(src as usize) >= n {
        return memcpy(dst, src, n);
    }
    // Overlapping with the destination ahead: copy from the end.
    asm!("std", "rep movsb", "cld", inout("rcx") n => _,
        inout("rdi") (dst as *mut u8).add(n).wrapping_sub(1) => _,
        inout("rsi") (src as *const u8).add(n).wrapping_sub(1) => _,
        options(nostack));
    dst
}
#[no_mangle]
pub unsafe extern "C" fn memcmp(a: *const c_void, b: *const c_void, n: usize) -> i32 {
    let (a, b) = (a as *const u8, b as *const u8);
    let mut i = 0;
    while i < n {
        let (x, y) = (*a.add(i), *b.add(i));
        if x != y {
            return x as i32 - y as i32;
        }
        i += 1;
    }
    0
}
#[no_mangle]
pub unsafe extern "C" fn bcmp(a: *const c_void, b: *const c_void, n: usize) -> i32 {
    memcmp(a, b, n)
}
