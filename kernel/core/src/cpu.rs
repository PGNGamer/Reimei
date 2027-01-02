//! Processor instructions and feature set-up.
use core::arch::asm;
use core::sync::atomic::{AtomicBool, AtomicU64, AtomicU8, Ordering::Relaxed};

/// Read by the interrupt entry code: save vector state with XSAVE or FXSAVE.
#[no_mangle]
pub static XSAVE_ON: AtomicU8 = AtomicU8::new(0);
pub static TSC_HZ: AtomicU64 = AtomicU64::new(0);
pub static TSC_DEADLINE: AtomicBool = AtomicBool::new(false);
pub static AVX: AtomicBool = AtomicBool::new(false);

#[inline]
pub unsafe fn inb(port: u16) -> u8 {
    let v: u8;
    asm!("in al, dx", in("dx") port, out("al") v, options(nomem, nostack, preserves_flags));
    v
}
#[inline]
pub unsafe fn outb(port: u16, v: u8) {
    asm!("out dx, al", in("dx") port, in("al") v, options(nomem, nostack, preserves_flags));
}
#[inline]
pub unsafe fn outl(port: u16, v: u32) {
    asm!("out dx, eax", in("dx") port, in("eax") v, options(nomem, nostack, preserves_flags));
}
#[inline]
pub fn rdtsc() -> u64 {
    let (lo, hi): (u32, u32);
    unsafe { asm!("rdtsc", out("eax") lo, out("edx") hi, options(nomem, nostack, preserves_flags)) };
    (hi as u64) << 32 | lo as u64
}
pub unsafe fn rdmsr(msr: u32) -> u64 {
    let (lo, hi): (u32, u32);
    asm!("rdmsr", in("ecx") msr, out("eax") lo, out("edx") hi, options(nomem, nostack, preserves_flags));
    (hi as u64) << 32 | lo as u64
}
pub unsafe fn wrmsr(msr: u32, v: u64) {
    asm!("wrmsr", in("ecx") msr, in("eax") v as u32, in("edx") (v >> 32) as u32,
        options(nomem, nostack, preserves_flags));
}
#[allow(unused_unsafe)]
pub fn cpuid(leaf: u32, sub: u32) -> [u32; 4] {
    let r = unsafe { core::arch::x86_64::__cpuid_count(leaf, sub) };
    [r.eax, r.ebx, r.ecx, r.edx]
}
pub fn delay_us(us: u64) {
    let end = rdtsc() + TSC_HZ.load(Relaxed) / 1_000_000 * us;
    while rdtsc() < end {
        core::hint::spin_loop();
    }
}
pub fn name() -> [u8; 48] {
    let mut out = [0u8; 48];
    if cpuid(0x8000_0000, 0)[0] >= 0x8000_0004 {
        for i in 0..3 {
            for (j, r) in cpuid(0x8000_0002 + i, 0).iter().enumerate() {
                let at = (i as usize * 4 + j) * 4;
                out[at..at + 4].copy_from_slice(&r.to_le_bytes());
            }
        }
    }
    out
}

const EFER: u32 = 0xC000_0080;
/// No-execute pages and the `syscall` instruction. Needed before the kernel's
/// own page tables are loaded, because they use the no-execute bit.
pub unsafe fn init_early() {
    wrmsr(EFER, rdmsr(EFER) | 0x801);
}

/// Per-core set-up. Run only once the kernel's page tables are loaded: turning
/// on SMEP under firmware tables could fault, since firmware may mark its
/// mappings as user-accessible.
pub unsafe fn init_features() {
    init_early();
    // Page attribute 1 becomes write-combining (paging::WC), for the screen.
    wrmsr(0x277, 0x0007_0406_0007_0106);
    let f1 = cpuid(1, 0);
    let f7 = if cpuid(0, 0)[0] >= 7 { cpuid(7, 0) } else { [0; 4] };
    let mut cr0: u64;
    asm!("mov {}, cr0", out(reg) cr0);
    cr0 = (cr0 | 1 << 16 | 1 << 5 | 1 << 1) & !(1 << 2 | 1 << 3); // write-protect on, FPU on
    asm!("mov cr0, {}", in(reg) cr0);
    let mut cr4: u64;
    asm!("mov {}, cr4", out(reg) cr4);
    cr4 |= 1 << 9 | 1 << 10 | 1 << 7; // SSE, global pages
    let xsave = f1[2] & 1 << 26 != 0;
    if xsave {
        cr4 |= 1 << 18;
    }
    if f7[1] & 1 << 7 != 0 {
        cr4 |= 1 << 20; // SMEP: the kernel never runs a game's code
    }
    if f7[1] & 1 << 20 != 0 {
        cr4 |= 1 << 21; // SMAP: nor touches its memory through the game's mapping
    }
    asm!("mov cr4, {}", in(reg) cr4);
    if xsave {
        let avx = f1[2] & 1 << 28 != 0;
        asm!("xsetbv", in("ecx") 0, in("eax") 3 | if avx { 4 } else { 0 }, in("edx") 0);
        AVX.store(avx, Relaxed);
        XSAVE_ON.store(1, Relaxed);
    }
    TSC_DEADLINE.store(f1[2] & 1 << 24 != 0, Relaxed);
    let cr3: u64;
    asm!("mov {}, cr3", out(reg) cr3);
    asm!("mov cr3, {}", in(reg) cr3);
}
