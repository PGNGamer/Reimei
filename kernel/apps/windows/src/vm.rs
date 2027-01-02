//! Windows' page-level memory: regions that are reserved, then given memory.
use crate::util::put;
use alloc::collections::BTreeMap;
use alloc::vec::Vec;
use reimei_sdk::abi::{sys, MAP_VA, PROT_EXEC, PROT_READ, PROT_WRITE, USER_END};
use reimei_sdk::{sync::Mutex, syscall};

const PAGE: usize = 4096;
const CHUNK: usize = 32 << 20;
pub const MEM_IMAGE: u32 = 0x100_0000;
pub const MEM_MAPPED: u32 = 0x4_0000;
pub const MEM_PRIVATE: u32 = 0x2_0000;
pub const RW: u32 = 4;

struct Region {
    /// Windows protection of each page; 0 is reserved without memory.
    pages: Vec<u8>,
    kind: u32,
    first: u32,
}
struct Space {
    regions: BTreeMap<usize, Region>,
    next: usize,
}
static VM: Mutex<Space> = Mutex::new(Space { regions: BTreeMap::new(), next: MAP_VA as usize + 0x10_0000 });

fn prot(p: u32) -> u64 {
    match p & 0xFF {
        2 => PROT_READ,
        4 | 8 => PROT_READ | PROT_WRITE,
        0x10 | 0x20 => PROT_READ | PROT_EXEC,
        0x40 | 0x80 => PROT_READ | PROT_WRITE | PROT_EXEC,
        _ => 0,
    }
}
unsafe fn each(nr: u64, mut a: usize, size: usize, x: u64) -> bool {
    let end = a + size;
    while a < end {
        let n = (end - a).min(CHUNK);
        if syscall(nr, a as u64, n as u64, x) < 0 {
            return false;
        }
        a += n;
    }
    true
}
impl Space {
    /// The region holding [a, a + size), and the page range in it.
    fn find(&mut self, a: usize, size: usize) -> Option<(usize, &mut Region, usize, usize)> {
        let (&base, r) = self.regions.range_mut(..=a).next_back()?;
        let (from, to) = ((a - base) / PAGE, a.checked_add(size)?.checked_sub(base)?.div_ceil(PAGE));
        if to > r.pages.len() || from >= r.pages.len() {
            return None;
        }
        Some((base, r, from, to.max(from + 1)))
    }
    unsafe fn commit(&mut self, a: usize, size: usize, p: u32) -> bool {
        let Some((base, r, from, to)) = self.find(a, size) else { return false };
        let at = base + from * PAGE;
        if !each(sys::MEM_MAP, at, (to - from) * PAGE, prot(p)) {
            // Give back what was new; what was there before stays.
            for i in from..to {
                if r.pages[i] == 0 {
                    syscall(sys::MEM_UNMAP, (base + i * PAGE) as u64, PAGE as u64, 0);
                }
            }
            return false;
        }
        r.pages[from..to].fill(p as u8);
        true
    }
}

pub fn alloc_kind(size: usize, commit: bool, p: u32, kind: u32, want: usize) -> usize {
    if size == 0 || size > 64 << 30 {
        return 0;
    }
    let mut vm = VM.lock();
    let pages = size.div_ceil(PAGE);
    // Large areas start on a 2 MiB boundary so that the kernel can use its
    // large pages for them.
    let align = if size >= 2 << 20 { 2 << 20 } else { 0x1_0000 };
    let base = if want != 0 {
        let want = want & !0xFFFF;
        let end = want.saturating_add(pages * PAGE);
        let clash = vm.regions.range(..end).next_back().is_some_and(|(b, r)| b + r.pages.len() * PAGE > want);
        if want < MAP_VA as usize || end > USER_END as usize || clash {
            return 0;
        }
        vm.next = vm.next.max(end);
        want
    } else {
        vm.next.next_multiple_of(align)
    };
    let mut state = Vec::new();
    if state.try_reserve_exact(pages).is_err() || base + pages * PAGE > USER_END as usize {
        return 0;
    }
    state.resize(pages, 0);
    vm.regions.insert(base, Region { pages: state, kind, first: p });
    if commit && !unsafe { vm.commit(base, pages * PAGE, p) } {
        vm.regions.remove(&base);
        return 0;
    }
    // An unused gap after each area catches code that runs off the end.
    vm.next = vm.next.max((base + pages * PAGE).next_multiple_of(0x1_0000) + 0x1_0000);
    base
}
/// Plain readable and writable memory.
pub fn alloc(size: usize) -> usize {
    alloc_kind(size, true, RW, MEM_PRIVATE, 0)
}
pub unsafe fn virtual_alloc(a: usize, size: usize, how: u32, p: u32) -> usize {
    let (commit, reserve) = (how & 0x1000 != 0, how & 0x2000 != 0);
    if a != 0 && !reserve {
        let start = a & !(PAGE - 1);
        let ok = commit && size > 0 && VM.lock().commit(start, size + a - start, p);
        return if ok { start } else { 0 };
    }
    alloc_kind(size, commit, p, MEM_PRIVATE, a)
}
pub unsafe fn free(a: usize) -> bool {
    let mut vm = VM.lock();
    let Some(r) = vm.regions.remove(&a) else { return false };
    each(sys::MEM_UNMAP, a, r.pages.len() * PAGE, 0)
}
pub unsafe fn decommit(a: usize, size: usize) -> bool {
    let mut vm = VM.lock();
    let Some((base, r, from, to)) = vm.find(a, size) else { return false };
    let to = if size == 0 { r.pages.len() } else { to };
    r.pages[from..to].fill(0);
    each(sys::MEM_UNMAP, base + from * PAGE, (to - from) * PAGE, 0)
}
/// Returns the old protection of the first page.
pub unsafe fn protect(a: usize, size: usize, p: u32) -> Option<u32> {
    let mut vm = VM.lock();
    let (base, r, from, to) = vm.find(a, size)?;
    if r.pages[from..to].contains(&0) {
        return None;
    }
    let old = r.pages[from] as u32;
    if !each(sys::MEM_PROTECT, base + from * PAGE, (to - from) * PAGE, prot(p)) {
        return None;
    }
    r.pages[from..to].fill(p as u8);
    Some(old)
}
/// Fill in a MEMORY_BASIC_INFORMATION.
pub unsafe fn query(a: usize, out: usize) {
    let mut vm = VM.lock();
    let page = a & !(PAGE - 1);
    core::ptr::write_bytes(out as *mut u8, 0, 48);
    put(out, 0, page);
    if let Some((base, r, from, _)) = vm.find(a, 1) {
        let p = r.pages[from];
        let n = r.pages[from..].iter().take_while(|&&q| q == p).count();
        put(out, 8, base);
        put(out, 16, r.first);
        put(out, 24, n * PAGE);
        put(out, 32, if p == 0 { 0x2000u32 } else { 0x1000 });
        put(out, 36, p as u32);
        put(out, 40, r.kind);
    } else {
        let next = vm.regions.range(a..).next().map_or(USER_END as usize, |(b, _)| *b);
        put(out, 24, next.saturating_sub(page).max(PAGE));
        put(out, 32, 0x1_0000u32);
        put(out, 36, 1u32);
    }
}
/// Is this address backed by memory the program may read?
pub fn readable(a: usize) -> bool {
    VM.lock().find(a, 1).is_some_and(|(_, r, i, _)| prot(r.pages[i] as u32) != 0)
}
