//! Memory for `Box`, `Vec` and friends. The kernel hands out 2 MiB blocks; this
//! cuts them into power-of-two pieces and keeps freed pieces for reuse.
use crate::sync::RawMutex;
use crate::{abi::sys, syscall};
use core::alloc::{GlobalAlloc, Layout};
use core::cell::UnsafeCell;
use core::ptr::null_mut;

const BLOCK: usize = 2 << 20;
const CLASSES: usize = 17; // 16 bytes .. 1 MiB

struct State {
    lists: [*mut u8; CLASSES],
    /// Freed large areas: (address, blocks).
    large: [(usize, usize); 32],
}
struct Heap {
    lock: RawMutex,
    state: UnsafeCell<State>,
}
unsafe impl Sync for Heap {}

#[global_allocator]
static HEAP: Heap = Heap {
    lock: RawMutex::new(),
    state: UnsafeCell::new(State { lists: [null_mut(); CLASSES], large: [(0, 0); 32] }),
};

fn grow(blocks: usize) -> *mut u8 {
    let r = unsafe { syscall(sys::MEM_GROW, blocks as u64, 0, 0) };
    if r < 0 {
        null_mut()
    } else {
        r as *mut u8
    }
}
fn size_of(l: &Layout) -> usize {
    l.size().max(l.align()).max(16).next_power_of_two()
}

unsafe impl GlobalAlloc for Heap {
    unsafe fn alloc(&self, l: Layout) -> *mut u8 {
        let size = size_of(&l);
        self.lock.lock();
        let s = &mut *self.state.get();
        let p = if size <= BLOCK / 2 {
            let c = size.trailing_zeros() as usize - 4;
            if s.lists[c].is_null() {
                let b = grow(1);
                if !b.is_null() {
                    for i in (0..BLOCK / size).rev() {
                        let piece = b.add(i * size);
                        *(piece as *mut *mut u8) = s.lists[c];
                        s.lists[c] = piece;
                    }
                }
            }
            let p = s.lists[c];
            if !p.is_null() {
                s.lists[c] = *(p as *mut *mut u8);
            }
            p
        } else {
            let blocks = size.div_ceil(BLOCK);
            match s.large.iter_mut().find(|e| e.1 >= blocks) {
                Some(e) => {
                    let p = e.0 as *mut u8;
                    *e = (0, 0);
                    p
                }
                None => grow(blocks),
            }
        };
        self.lock.unlock();
        p
    }
    unsafe fn dealloc(&self, p: *mut u8, l: Layout) {
        let size = size_of(&l);
        self.lock.lock();
        let s = &mut *self.state.get();
        if size <= BLOCK / 2 {
            let c = size.trailing_zeros() as usize - 4;
            *(p as *mut *mut u8) = s.lists[c];
            s.lists[c] = p;
        } else if let Some(e) = s.large.iter_mut().find(|e| e.1 == 0) {
            *e = (p as usize, size.div_ceil(BLOCK));
        }
        self.lock.unlock();
    }
}
