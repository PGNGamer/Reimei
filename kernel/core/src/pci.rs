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
