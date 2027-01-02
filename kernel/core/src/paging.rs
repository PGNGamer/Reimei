//! Address translation. The kernel sees physical memory one to one; each game
//! gets its own tables that add only its own memory.
use crate::mem::{self, BLOCK, PAGE};
use crate::uefi::{BootInfo, MemRegion};
use core::sync::atomic::{AtomicU64, Ordering};

pub const P: u64 = 1;
pub const W: u64 = 2;
pub const U: u64 = 4;
/// Write-combining. Works because `cpu::init_features` programs the PAT.
pub const WC: u64 = 8;
pub const UC: u64 = 8 | 16;
const BIG: u64 = 0x80;
pub const G: u64 = 0x100;
/// Software bit: this memory is lent to the game and is not freed with it.
pub const LENT: u64 = 0x200;
pub const NX: u64 = 1 << 63;
const ADDR: u64 = 0x000F_FFFF_FFFF_F000;

static KERNEL_ROOT: AtomicU64 = AtomicU64::new(0);
pub fn kernel_root() -> u64 {
    KERNEL_ROOT.load(Ordering::Relaxed)
}

#[inline]
unsafe fn entry(table: u64, va: u64, level: u32) -> *mut u64 {
    (table as *mut u64).add((va >> (12 + 9 * level)) as usize & 511)
}

/// Walk to the entry for `va` at `level` (0 = 4 KiB, 1 = 2 MiB, 2 = 1 GiB),
/// making tables and splitting large pages on the way.
unsafe fn walk(root: u64, va: u64, level: u32) -> Option<*mut u64> {
    let mut table = root;
    for l in (level + 1..=3).rev() {
        let e = entry(table, va, l);
        if *e & P == 0 {
            *e = mem::alloc_page()? | P | W | U;
        } else if *e & BIG != 0 {
            let t = mem::alloc_page()?;
            let step = 1u64 << (12 + 9 * (l - 1));
            let flags = (*e & !ADDR) & if l == 1 { !BIG } else { !0 };
            for i in 0..512 {
                *(t as *mut u64).add(i) = (*e & ADDR) + i as u64 * step | flags;
            }
            *e = t | P | W | U;
        }
        table = *e & ADDR;
    }
    Some(entry(table, va, level))
}

pub unsafe fn map_page(root: u64, va: u64, pa: u64, flags: u64) -> Option<()> {
    *walk(root, va, 0)? = pa | flags | P;
    Some(())
}
pub unsafe fn map_block(root: u64, va: u64, pa: u64, flags: u64) -> Option<()> {
    *walk(root, va, 1)? = pa | flags | P | BIG;
    Some(())
}

/// Physical address behind a game's address, if the game itself may access it.
/// The kernel reaches game memory only through this, never through the game's
/// own pointer.
pub fn user_to_phys(root: u64, va: u64) -> Option<u64> {
    user_to_phys_for(root, va, 0)
}
/// The same, and the game may also write there if `need` is W.
pub fn user_to_phys_for(root: u64, va: u64, need: u64) -> Option<u64> {
    if !(reimei_abi::USER_BASE..reimei_abi::USER_END).contains(&va) {
        return None;
    }
    let mut table = root;
    for l in (0..=3).rev() {
        let e = unsafe { *entry(table, va, l) };
        if e & (P | U | need) != P | U | need {
            return None;
        }
        if l == 0 || e & BIG != 0 {
            let mask = (1u64 << (12 + 9 * l)) - 1;
            return Some((e & ADDR & !mask) | (va & mask));
        }
        table = e & ADDR;
    }
    None
}

/// Is anything mapped at `va`, whatever its protection? Gives the level.
pub fn mapped(root: u64, va: u64) -> Option<u32> {
    let mut table = root;
    for l in (0..=3).rev() {
        let e = unsafe { *entry(table, va, l) };
        if e & P == 0 {
            return None;
        }
        if l == 0 || e & BIG != 0 {
            return Some(l);
        }
        table = e & ADDR;
    }
    None
}
/// No tables below the 2 MiB slot that holds `va`, so a block can go there.
pub fn block_free(root: u64, va: u64) -> bool {
    let mut table = root;
    for l in (1..=3).rev() {
        let e = unsafe { *entry(table, va, l) };
        if e & P == 0 {
            return true;
        }
        if e & BIG != 0 {
            return false;
        }
        table = e & ADDR;
    }
    false
}
/// Change the protection of the page or whole block at `va`.
pub unsafe fn protect(root: u64, va: u64, level: u32, flags: u64) -> Option<()> {
    let e = walk(root, va, level)?;
    *e = *e & !(U | W | NX) | flags;
    Some(())
}
/// Take away the page or whole block at `va`. Returns its memory, which may be
/// reused only after every core has forgotten the old translation.
pub unsafe fn unmap(root: u64, va: u64, level: u32) -> Option<u64> {
    let e = walk(root, va, level)?;
    let old = *e;
    *e = 0;
    Some(old & ADDR & !((1u64 << (12 + 9 * level)) - 1))
}

const MAP_TYPES: [u32; 11] = [0, 1, 2, 3, 4, 5, 6, 7, 9, 10, 14];
fn wants_map(r: &MemRegion) -> bool {
    // Ignore absurd "reserved" ranges some firmware reports high up.
    MAP_TYPES.contains(&r.kind) && r.start + r.pages * PAGE <= 64 << 40 && !(r.kind == 0 && r.start >= 1 << 32)
}

/// Build the kernel's own tables: all memory readable and writable but not
/// executable, except the kernel's code, which is executable but not writable.
pub unsafe fn init(info: &BootInfo) {
    // The top table must sit below 4 GiB: the other cores load it while still
    // in 32-bit mode. The second low page is kept for that.
    let root = if info.low_pages != 0 { info.low_pages + PAGE } else { mem::alloc_page().unwrap() };
    mem::zero(root, PAGE);
    KERNEL_ROOT.store(root, Ordering::Relaxed);
    for r in info.regions.iter().filter(|r| wants_map(r)) {
        let end = r.start + r.pages * PAGE;
        let mut a = r.start & !(BLOCK - 1);
        while a < end {
            map_block(root, a, a, W | G | NX).unwrap();
            a += BLOCK;
        }
    }
    if info.low_pages != 0 {
        map_page(root, info.low_pages, info.low_pages, W).unwrap();
    }
    if let Some(s) = &info.screen {
        map_device(s.base, s.size as u64, WC);
    }
    // Kernel image, from the section list in its own header.
    let base = info.image.0;
    let pe = base + *((base + 0x3C) as *const u32) as u64;
    let sections = *((pe + 6) as *const u16) as u64;
    let table = pe + 24 + *((pe + 20) as *const u16) as u64;
    for i in 0..sections {
        let s = table + i * 40;
        let size = *((s + 8) as *const u32) as u64;
        let start = base + *((s + 12) as *const u32) as u64;
        let flags = *((s + 36) as *const u32);
        let f = if flags & 0x2000_0000 != 0 {
            0
        } else if flags & 0x8000_0000 != 0 {
            W | NX
        } else {
            NX
        };
        let mut a = start & !(PAGE - 1);
        while a < start + size {
            map_page(root, a, a, f | G).unwrap();
            a += PAGE;
        }
    }
}

/// Map device registers or screen memory. Only used while one core is running.
pub unsafe fn map_device(pa: u64, len: u64, cache: u64) {
    let root = kernel_root();
    let end = pa + len;
    let mut a = pa & !(PAGE - 1);
    while a < end {
        if a % BLOCK == 0 && end - a >= BLOCK {
            map_block(root, a, a, W | G | NX | cache).unwrap();
            a += BLOCK;
        } else {
            map_page(root, a, a, W | G | NX | cache).unwrap();
            a += PAGE;
        }
    }
}

const USER_FIRST: usize = 128; // top-level slots that belong to the game
const USER_LAST: usize = 224;

pub fn new_user_root() -> Option<u64> {
    let root = mem::alloc_page()?;
    unsafe {
        core::ptr::copy_nonoverlapping(kernel_root() as *const u64, root as *mut u64, USER_FIRST);
    }
    Some(root)
}

unsafe fn free_level(table: u64, level: u32) {
    for i in 0..512 {
        let e = *(table as *const u64).add(i);
        if e & P == 0 {
            continue;
        }
        if level == 0 || e & BIG != 0 {
            if e & LENT == 0 {
                if level == 0 {
                    mem::free_page(e & ADDR)
                } else {
                    mem::free_block(e & ADDR & !(BLOCK - 1))
                }
            }
        } else {
            free_level(e & ADDR, level - 1);
        }
    }
    mem::free_page(table);
}
/// Free a game's memory and tables. No core may still be using them.
pub unsafe fn free_user_root(root: u64) {
    for i in USER_FIRST..USER_LAST {
        let e = *(root as *const u64).add(i);
        if e & P != 0 {
            free_level(e & ADDR, 2);
        }
    }
    mem::free_page(root);
}
