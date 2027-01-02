//! Physical memory and the kernel heap.
//!
//! Memory is kept as 2 MiB blocks, because that is what games get: one address
//! translation entry covers 2 MiB instead of 4 KiB. Blocks are broken into 4 KiB
//! pages only for page tables, stacks and program images.
use crate::sync::SpinLock;
use crate::uefi::MemRegion;
use core::alloc::{GlobalAlloc, Layout};
use core::ptr;

pub const PAGE: u64 = 4096;
pub const BLOCK: u64 = 2 << 20;

struct Node {
    next: *mut Node,
}
struct Stack(*mut Node);
impl Stack {
    unsafe fn push(&mut self, addr: u64) {
        let n = addr as *mut Node;
        (*n).next = self.0;
        self.0 = n;
    }
    unsafe fn pop(&mut self) -> Option<u64> {
        if self.0.is_null() {
            return None;
        }
        let n = self.0;
        self.0 = (*n).next;
        Some(n as u64)
    }
}

pub struct Frames {
    pages: Stack,
    blocks: Stack,
    pub free: u64,
    pub total: u64,
}
unsafe impl Send for Frames {}
pub static FRAMES: SpinLock<Frames> =
    SpinLock::new(Frames { pages: Stack(ptr::null_mut()), blocks: Stack(ptr::null_mut()), free: 0, total: 0 });

impl Frames {
    unsafe fn add(&mut self, mut start: u64, end: u64) {
        start = start.max(1 << 20); // leave the first MiB to the firmware
        if start >= end {
            return;
        }
        self.free += end - start;
        self.total += end - start;
        while start < end {
            if start % BLOCK == 0 && end - start >= BLOCK {
                self.blocks.push(start);
                start += BLOCK;
            } else {
                self.pages.push(start);
                start += PAGE;
            }
        }
    }
    fn page(&mut self) -> Option<u64> {
        unsafe {
            if self.pages.0.is_null() {
                let b = self.blocks.pop()?;
                for i in (0..BLOCK / PAGE).rev() {
                    self.pages.push(b + i * PAGE);
                }
            }
            self.free -= PAGE;
            self.pages.pop()
        }
    }
    fn block(&mut self) -> Option<u64> {
        unsafe {
            let b = self.blocks.pop()?;
            self.free -= BLOCK;
            Some(b)
        }
    }
}

const CONVENTIONAL: u32 = 7;

/// Hand ordinary free memory to the kernel, keeping back one contiguous area of
/// `reserve` bytes (the display buffers). Returns its address.
pub unsafe fn init(regions: &[MemRegion], reserve: u64) -> u64 {
    let reserve = reserve.next_multiple_of(BLOCK);
    let mut f = FRAMES.lock();
    let mut reserved = 0;
    for r in regions.iter().filter(|r| r.kind == CONVENTIONAL) {
        let (start, end) = (r.start, r.start + r.pages * PAGE);
        let aligned = start.max(1 << 20).next_multiple_of(BLOCK);
        if reserved == 0 && reserve > 0 && aligned + reserve <= end {
            reserved = aligned;
            f.add(start, aligned);
            f.add(aligned + reserve, end);
        } else {
            f.add(start, end);
        }
    }
    assert!(reserve == 0 || reserved != 0, "not enough memory for the display");
    reserved
}

/// Firmware start-up memory is free once nothing uses its stack or page tables.
pub unsafe fn reclaim_firmware(regions: &[MemRegion]) {
    let mut f = FRAMES.lock();
    for r in regions.iter().filter(|r| r.kind == 3 || r.kind == 4) {
        f.add(r.start, r.start + r.pages * PAGE);
    }
}

pub fn alloc_page() -> Option<u64> {
    let p = FRAMES.lock().page()?;
    unsafe { zero(p, PAGE) };
    Some(p)
}
pub fn alloc_block() -> Option<u64> {
    let p = FRAMES.lock().block()?;
    unsafe { zero(p, BLOCK) };
    Some(p)
}
pub unsafe fn free_page(p: u64) {
    let mut f = FRAMES.lock();
    f.pages.push(p);
    f.free += PAGE;
}
pub unsafe fn free_block(p: u64) {
    let mut f = FRAMES.lock();
    f.blocks.push(p);
    f.free += BLOCK;
}
pub unsafe fn zero(p: u64, len: u64) {
    core::arch::asm!("rep stosq", inout("rcx") len / 8 => _, inout("rdi") p => _, in("rax") 0u64,
        options(nostack, preserves_flags));
}

/// Kernel heap: power-of-two sizes from 16 bytes to 2 MiB, one free list each.
struct Heap {
    lists: SpinLock<[Stack; 18]>,
}
unsafe impl Send for Stack {}
#[global_allocator]
static HEAP: Heap = Heap { lists: SpinLock::new([const { Stack(ptr::null_mut()) }; 18]) };

fn class(l: &Layout) -> usize {
    let size = l.size().max(l.align()).max(16).next_power_of_two();
    size.trailing_zeros() as usize - 4
}
unsafe impl GlobalAlloc for Heap {
    unsafe fn alloc(&self, l: Layout) -> *mut u8 {
        let c = class(&l);
        if c >= 18 {
            return ptr::null_mut();
        }
        let mut lists = self.lists.lock();
        if let Some(p) = lists[c].pop() {
            return p as *mut u8;
        }
        let size = 16u64 << c;
        let (base, span) = if size < PAGE {
            (FRAMES.lock().page(), PAGE)
        } else {
            (FRAMES.lock().block(), BLOCK)
        };
        let Some(base) = base else { return ptr::null_mut() };
        for i in (1..span / size).rev() {
            lists[c].push(base + i * size);
        }
        base as *mut u8
    }
    unsafe fn dealloc(&self, p: *mut u8, l: Layout) {
        self.lists.lock()[class(&l)].push(p as u64);
    }
}
