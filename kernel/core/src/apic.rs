//! Interrupt controllers and the per-core timer.
use crate::cpu::{self, outb, rdmsr, wrmsr};
use crate::paging;
use core::sync::atomic::{AtomicBool, AtomicU64, Ordering::Relaxed};

static X2: AtomicBool = AtomicBool::new(false);
static BASE: AtomicU64 = AtomicU64::new(0);
/// Timer counts per clock cycle, as a 32.32 fraction (used without TSC-deadline).
static RATIO: AtomicU64 = AtomicU64::new(0);

pub struct Acpi {
    pub lapics: [u32; 64],
    pub n: usize,
    pub ioapic: u64,
    pub gsi_base: u32,
    /// (input pin, flags) for the keyboard and mouse lines.
    pub irq1: (u32, u16),
    pub irq12: (u32, u16),
}

unsafe fn r<T: Copy>(a: u64) -> T {
    (a as *const T).read_unaligned()
}

/// Read the list of processors and the I/O interrupt controller from ACPI.
pub unsafe fn parse(rsdp: u64) -> Acpi {
    let mut a = Acpi { lapics: [0; 64], n: 0, ioapic: 0, gsi_base: 0, irq1: (1, 0), irq12: (12, 0) };
    if rsdp == 0 {
        return a;
    }
    let (sdt, width) = if r::<u8>(rsdp + 15) >= 2 && r::<u64>(rsdp + 24) != 0 {
        (r::<u64>(rsdp + 24), 8)
    } else {
        (r::<u32>(rsdp + 16) as u64, 4)
    };
    let count = (r::<u32>(sdt + 4) as u64).saturating_sub(36) / width;
    for i in 0..count {
        let t = if width == 8 { r::<u64>(sdt + 36 + i * 8) } else { r::<u32>(sdt + 36 + i * 4) as u64 };
        if r::<[u8; 4]>(t) != *b"APIC" {
            continue;
        }
        let end = t + r::<u32>(t + 4) as u64;
        let mut p = t + 44;
        while p + 2 <= end {
            let len = r::<u8>(p + 1) as u64;
            if len < 2 {
                break;
            }
            match r::<u8>(p) {
                0 if r::<u32>(p + 4) & 1 != 0 && a.n < 64 => {
                    a.lapics[a.n] = r::<u8>(p + 3) as u32;
                    a.n += 1;
                }
                9 if r::<u32>(p + 8) & 1 != 0 && a.n < 64 => {
                    a.lapics[a.n] = r::<u32>(p + 4);
                    a.n += 1;
                }
                1 if a.ioapic == 0 => {
                    a.ioapic = r::<u32>(p + 4) as u64;
                    a.gsi_base = r::<u32>(p + 8);
                }
                2 => match r::<u8>(p + 3) {
                    1 => a.irq1 = (r::<u32>(p + 4), r::<u16>(p + 8)),
                    12 => a.irq12 = (r::<u32>(p + 4), r::<u16>(p + 8)),
                    _ => {}
                },
                _ => {}
            }
            p += len;
        }
    }
    a
}

unsafe fn rd(reg: u32) -> u32 {
    if X2.load(Relaxed) {
        rdmsr(0x800 + (reg >> 4)) as u32
    } else {
        ((BASE.load(Relaxed) + reg as u64) as *const u32).read_volatile()
    }
}
unsafe fn wr(reg: u32, v: u32) {
    if X2.load(Relaxed) {
        wrmsr(0x800 + (reg >> 4), v as u64)
    } else {
        ((BASE.load(Relaxed) + reg as u64) as *mut u32).write_volatile(v)
    }
}

/// Once, on the first core: find the local controller and silence the old PIC.
pub unsafe fn init() {
    let b = rdmsr(0x1B);
    // Keep the mode the firmware chose.
    X2.store(b & 1 << 10 != 0, Relaxed);
    if b & 1 << 10 == 0 {
        BASE.store(b & 0xF_FFFF_F000, Relaxed);
        paging::map_device(b & 0xF_FFFF_F000, 4096, paging::UC);
    }
    for (port, v) in [(0x20, 0x11), (0xA0, 0x11), (0x21, 0x20), (0xA1, 0x28), (0x21, 4), (0xA1, 2), (0x21, 1), (0xA1, 1), (0x21, 0xFF), (0xA1, 0xFF)] {
        outb(port, v);
    }
}

pub unsafe fn init_cpu() {
    wrmsr(0x1B, rdmsr(0x1B) | 1 << 11);
    wr(0xF0, 0x1FF);
    wr(0x80, 0);
    wr(0x370, 1 << 16);
    wr(0x3E0, 3); // timer counts once per 16 bus cycles
    let mode = if cpu::TSC_DEADLINE.load(Relaxed) { 2 << 17 } else { 0 };
    wr(0x320, crate::arch::V_TIMER as u32 | mode);
}

pub unsafe fn calibrate() {
    if cpu::TSC_DEADLINE.load(Relaxed) {
        return;
    }
    let t0 = cpu::rdtsc();
    wr(0x380, u32::MAX);
    cpu::delay_us(10_000);
    let counts = (u32::MAX - rd(0x390)) as u64;
    let cycles = cpu::rdtsc() - t0;
    wr(0x380, 0);
    RATIO.store((counts << 32) / cycles.max(1), Relaxed);
}

pub unsafe fn id() -> u32 {
    if X2.load(Relaxed) {
        rd(0x20)
    } else {
        rd(0x20) >> 24
    }
}
#[inline]
pub unsafe fn eoi() {
    wr(0xB0, 0);
}
unsafe fn icr(dest: u32, v: u32) {
    if X2.load(Relaxed) {
        wrmsr(0x830, (dest as u64) << 32 | v as u64);
    } else {
        wr(0x310, dest << 24);
        wr(0x300, v);
    }
}
pub unsafe fn ipi(dest: u32, vector: u64) {
    icr(dest, vector as u32);
}
pub unsafe fn start_core(dest: u32, page: u64) {
    icr(dest, 0x4500);
    cpu::delay_us(10_000);
    for _ in 0..2 {
        icr(dest, 0x4600 | (page >> 12) as u32);
        cpu::delay_us(300);
    }
}

/// Interrupt this core when the clock reaches `tsc`; u64::MAX means never.
pub unsafe fn set_deadline(tsc: u64) {
    if cpu::TSC_DEADLINE.load(Relaxed) {
        wrmsr(0x6E0, if tsc == u64::MAX { 0 } else { tsc.max(1) });
    } else if tsc == u64::MAX {
        wr(0x380, 0);
    } else {
        let dt = tsc.saturating_sub(cpu::rdtsc());
        let counts = (dt as u128 * RATIO.load(Relaxed) as u128) >> 32;
        wr(0x380, counts.clamp(1, u32::MAX as u128) as u32);
    }
}

/// Switch off every device line. Firmware can leave some pointing at vectors
/// the kernel uses for something else.
pub unsafe fn mask_all(a: &Acpi) {
    if a.ioapic == 0 {
        return;
    }
    (a.ioapic as *mut u32).write_volatile(1);
    let pins = (((a.ioapic + 0x10) as *const u32).read_volatile() >> 16 & 0xFF) + 1;
    for pin in 0..pins {
        (a.ioapic as *mut u32).write_volatile(0x10 + 2 * pin);
        ((a.ioapic + 0x10) as *mut u32).write_volatile(1 << 16);
    }
}

/// Send a device line to a vector on one core.
pub unsafe fn route(a: &Acpi, line: (u32, u16), vector: u64, dest: u32) {
    if a.ioapic == 0 || line.0 < a.gsi_base {
        return;
    }
    let pin = line.0 - a.gsi_base;
    let io = |reg: u32, v: u32| {
        (a.ioapic as *mut u32).write_volatile(reg);
        ((a.ioapic + 0x10) as *mut u32).write_volatile(v);
    };
    let low = line.1 & 3 == 3;
    let level = line.1 >> 2 & 3 == 3;
    io(0x11 + 2 * pin, dest << 24);
    io(0x10 + 2 * pin, vector as u32 | (low as u32) << 13 | (level as u32) << 15);
}
