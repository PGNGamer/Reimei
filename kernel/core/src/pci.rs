//! PCI configuration space, through the classic I/O ports.
use core::arch::asm;

unsafe fn select(bus: u32, devfn: u32, off: u32) {
    asm!("out dx, eax", in("dx") 0xCF8u16, in("eax") 0x8000_0000 | bus << 16 | devfn << 8 | off & 0xFC,
        options(nomem, nostack, preserves_flags));
}
pub unsafe fn read(bus: u32, devfn: u32, off: u32) -> u32 {
    select(bus, devfn, off);
    let v: u32;
    asm!("in eax, dx", in("dx") 0xCFCu16, out("eax") v, options(nomem, nostack, preserves_flags));
    v
}
pub unsafe fn write(bus: u32, devfn: u32, off: u32, v: u32) {
    select(bus, devfn, off);
    asm!("out dx, eax", in("dx") 0xCFCu16, in("eax") v, options(nomem, nostack, preserves_flags));
}

/// Call `f(bus, devfn, class code)` for every device; stop when it returns true.
pub unsafe fn find(mut f: impl FnMut(u32, u32, u32) -> bool) {
    for bus in 0..256 {
        for devfn in 0..256 {
            if devfn & 7 != 0 && read(bus, devfn & !7, 0x0C) >> 16 & 0x80 == 0 {
                continue;
            }
            if read(bus, devfn, 0) & 0xFFFF != 0xFFFF && f(bus, devfn, read(bus, devfn, 8) >> 8) {
                return;
            }
        }
    }
}

/// The device's first memory register area.
pub unsafe fn bar0(bus: u32, devfn: u32) -> Option<(u64, u64)> {
    let bar = read(bus, devfn, 0x10);
    if bar & 1 != 0 {
        return None;
    }
    let mut base = (bar & !0xF) as u64;
    if bar & 6 == 4 {
        base |= (read(bus, devfn, 0x14) as u64) << 32;
    }
    // Its size: write ones, read back, restore.
    write(bus, devfn, 0x10, !0);
    let size = (!(read(bus, devfn, 0x10) & !0xF)).wrapping_add(1) as u64;
    write(bus, devfn, 0x10, bar);
    (base != 0).then_some((base, size))
}

/// Memory access and bus mastering on, the shared interrupt line off, and a
/// direct interrupt (MSI) to one core on `vector` if the device offers it.
pub unsafe fn enable(bus: u32, devfn: u32, apic_id: u32, vector: u64) -> bool {
    write(bus, devfn, 4, read(bus, devfn, 4) & 0xFFFF | 0x406);
    if read(bus, devfn, 4) >> 16 & 0x10 == 0 || apic_id >= 256 {
        return false;
    }
    let mut cap = read(bus, devfn, 0x34) & 0xFC;
    for _ in 0..48 {
        if cap == 0 {
            break;
        }
        let head = read(bus, devfn, cap);
        if head & 0xFF == 5 {
            let wide = head >> 16 & 0x80 != 0;
            write(bus, devfn, cap + 4, 0xFEE0_0000 | apic_id << 12);
            if wide {
                write(bus, devfn, cap + 8, 0);
            }
            let data = cap + if wide { 12 } else { 8 };
            write(bus, devfn, data, read(bus, devfn, data) & !0xFFFF | vector as u32);
            write(bus, devfn, cap, head & !(0x70 << 16) | 1 << 16);
            return true;
        }
        cap = head >> 8 & 0xFC;
    }
    false
}
