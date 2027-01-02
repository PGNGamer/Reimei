//! `malloc` and `HeapAlloc`: blocks that remember their own size.
use crate::vm;
use alloc::alloc::{alloc, dealloc, Layout};

const HEAD: usize = 16;
const BIG: usize = 512 * 1024;
const LIVE: u64 = 0x5245_494D_4549_0001;

fn layout(size: usize) -> Layout {
    unsafe { Layout::from_size_align_unchecked(size + HEAD, 16) }
}
/// Returns 0 when there is no memory. Blocks are 16-byte aligned.
pub unsafe fn malloc(size: usize) -> usize {
    if size > 64 << 30 {
        return 0;
    }
    let p = if size >= BIG { vm::alloc(size + HEAD) } else { alloc(layout(size)) as usize };
    if p == 0 {
        return 0;
    }
    (p as *mut u64).write(size as u64);
    (p as *mut u64).add(1).write(LIVE);
    p + HEAD
}
pub unsafe fn zalloc(size: usize) -> usize {
    let p = malloc(size);
    if p != 0 && size < BIG {
        core::ptr::write_bytes(p as *mut u8, 0, size);
    }
    p
}
unsafe fn valid(p: usize) -> bool {
    p > HEAD && p % 16 == 0 && ((p - 8) as *const u64).read() == LIVE
}
pub unsafe fn free(p: usize) -> bool {
    if p == 0 {
        return true;
    }
    if !valid(p) {
        return false; // freed twice, or never ours; leave it alone
    }
    let size = size(p);
    ((p - 8) as *mut u64).write(0);
    if size >= BIG {
        vm::free(p - HEAD)
    } else {
        dealloc((p - HEAD) as *mut u8, layout(size));
        true
    }
}
pub unsafe fn size(p: usize) -> usize {
    if valid(p) {
        ((p - HEAD) as *const u64).read() as usize
    } else {
        usize::MAX
    }
}
/// What a block of this size can hold without moving.
fn room(size: usize) -> usize {
    if size >= BIG {
        (size + HEAD).next_multiple_of(4096) - HEAD
    } else {
        (size + HEAD).max(32).next_power_of_two() - HEAD
    }
}
pub unsafe fn realloc(p: usize, new: usize, zero: bool) -> usize {
    if p == 0 {
        return if zero { zalloc(new) } else { malloc(new) };
    }
    if !valid(p) {
        return 0;
    }
    let old = size(p);
    let same = (old >= BIG) == (new >= BIG) && new <= room(old) && room(new) == room(old);
    let q = if same {
        ((p - HEAD) as *mut u64).write(new as u64);
        p
    } else {
        let q = malloc(new);
        if q == 0 {
            return 0;
        }
        core::ptr::copy_nonoverlapping(p as *const u8, q as *mut u8, old.min(new));
        free(p);
        q
    };
    if zero && new > old {
        core::ptr::write_bytes((q + old) as *mut u8, 0, new - old);
    }
    q
}
