//! USB keyboards and mice, through an xHCI controller.
//!
//! One kernel thread on the system core owns the controller. It sets it up,
//! addresses each device plugged into a port on the PC itself, and for
//! keyboards and mice that speak the simple "boot" protocol it keeps one
//! transfer waiting on their interrupt endpoint. Each report that arrives is
//! turned into the same events the PS/2 path produces.
//!
//! Not handled yet: devices behind a USB hub, and the older EHCI/UHCI/OHCI
//! controllers (on Intel boards the ports are switched over to xHCI instead).
use crate::mem::{alloc_page, free_page, PAGE};
use crate::sched::{self, Thread};
use crate::sync::Global;
use crate::{input, log, paging, pci};
use core::ptr::null_mut;
use core::sync::atomic::{AtomicBool, AtomicPtr, Ordering::SeqCst};

const KEYBOARD: u8 = 1;
const MOUSE: u8 = 2;

struct Found {
    bus: u32,
    devfn: u32,
    base: u64,
    msi: bool,
}
static FOUND: Global<Option<Found>> = Global::new();
static THREAD: AtomicPtr<Thread> = AtomicPtr::new(null_mut());
static IRQ: AtomicBool = AtomicBool::new(false);

unsafe fn r32(a: u64) -> u32 {
    (a as *const u32).read_volatile()
}
unsafe fn w32(a: u64, v: u32) {
    (a as *mut u32).write_volatile(v)
}
unsafe fn w64(a: u64, v: u64) {
    w32(a, v as u32);
    w32(a + 4, (v >> 32) as u32);
}

/// Look for a controller and map its registers. Runs during start-up, while
/// only one core is running; the rest happens in the driver's thread.
pub unsafe fn find(apic_id: u32) {
    FOUND.set(None);
    for bus in 0..256 {
        for devfn in 0..256 {
            if devfn & 7 != 0 && pci::read(bus, devfn & !7, 0x0C) >> 16 & 0x80 == 0 {
                continue;
            }
            if pci::read(bus, devfn, 0) & 0xFFFF == 0xFFFF || pci::read(bus, devfn, 8) >> 8 != 0x0C_0330 {
                continue;
            }
            let bar = pci::read(bus, devfn, 0x10);
            if bar & 1 != 0 {
                continue;
            }
            let mut base = (bar & !0xF) as u64;
            if bar & 6 == 4 {
                base |= (pci::read(bus, devfn, 0x14) as u64) << 32;
            }
            if base == 0 {
                continue;
            }
            // Size of the register area: write ones, read back, restore.
            pci::write(bus, devfn, 0x10, !0);
            let size = (!(pci::read(bus, devfn, 0x10) & !0xF)).wrapping_add(1) as u64;
            pci::write(bus, devfn, 0x10, bar);
            paging::map_device(base, size.clamp(0x1_0000, 0x10_0000), paging::UC);

            if pci::read(bus, devfn, 0) & 0xFFFF == 0x8086 {
                // Intel boards wire each port to both an old and a new
                // controller. Take every port the board allows.
                pci::write(bus, devfn, 0xD8, pci::read(bus, devfn, 0xDC));
                pci::write(bus, devfn, 0xD0, pci::read(bus, devfn, 0xD4));
            }
            // Memory access and bus mastering on, the shared interrupt line off.
            pci::write(bus, devfn, 4, pci::read(bus, devfn, 4) & 0xFFFF | 0x406);
            // Ask for a direct interrupt (MSI) to the system core, if offered.
            let mut msi = false;
            if pci::read(bus, devfn, 4) >> 16 & 0x10 != 0 {
                let mut cap = pci::read(bus, devfn, 0x34) & 0xFC;
                for _ in 0..48 {
                    if cap == 0 {
                        break;
                    }
                    let head = pci::read(bus, devfn, cap);
                    if head & 0xFF == 5 {
                        let wide = head >> 16 & 0x80 != 0;
                        pci::write(bus, devfn, cap + 4, 0xFEE0_0000 | apic_id << 12);
                        if wide {
                            pci::write(bus, devfn, cap + 8, 0);
                        }
                        let data = cap + if wide { 12 } else { 8 };
                        pci::write(bus, devfn, data, pci::read(bus, devfn, data) & !0xFFFF | crate::arch::V_USB as u32);
                        pci::write(bus, devfn, cap, head & !(0x70 << 16) | 1 << 16);
                        msi = apic_id < 256;
                        break;
                    }
                    cap = head >> 8 & 0xFC;
                }
            }
            FOUND.set(Some(Found { bus, devfn, base, msi }));
            return;
        }
    }
}

pub unsafe fn start() {
    match FOUND.get() {
        Some(_) => THREAD.store(sched::spawn_kernel(0, thread), SeqCst),
        None => log!("usb: no xHCI controller, so no USB keyboard or mouse"),
    }
}

/// The controller's interrupt.
pub unsafe fn irq() {
    IRQ.store(true, SeqCst);
    sched::wake_kernel(THREAD.load(SeqCst));
}

/// A queue of 255 requests in one page; the last slot links back to the first.
struct Ring {
    base: u64,
    at: usize,
    cycle: u32,
}
impl Ring {
    fn new() -> Option<Ring> {
        Some(Ring { base: alloc_page()?, at: 0, cycle: 1 })
    }
    unsafe fn push(&mut self, param: u64, status: u32, control: u32) {
        let t = self.base + self.at as u64 * 16;
        w64(t, param);
        w32(t + 8, status);
        w32(t + 12, control | self.cycle);
        self.at += 1;
        if self.at == 255 {
            let t = self.base + 255 * 16;
            w64(t, self.base);
            w32(t + 8, 0);
            w32(t + 12, 6 << 10 | 2 | self.cycle);
            self.at = 0;
            self.cycle ^= 1;
        }
    }
    fn next(&self) -> u64 {
        self.base + self.at as u64 * 16 | self.cycle as u64
    }
}

struct Hid {
    kind: u8,
    dci: u32,
    ring: Ring,
    buf: u64,
    len: u32,
    prev: [u8; 8],
    buttons: u32,
}
struct Device {
    slot: u32,
    port: u32,
    out: u64,
    inp: u64,
    ep0: Ring,
    hids: [Option<Hid>; 2],
}
struct Xhci {
    op: u64,
    rt: u64,
    db: u64,
    ctx: u64,
    ports: u32,
    dcbaa: u64,
    cmd: Ring,
    events: u64,
    ev_at: usize,
    ev_cycle: u32,
    cmd_done: Option<(u32, u32)>,
    ep0_done: Option<u32>,
    changed: u64,
    devices: [Option<Device>; 16],
}

/// Keyboard usage number to PC set-1 scan code (0x80 added for extended keys).
static USAGE: [u8; 0x66] = [
    0, 0, 0, 0, 0x1E, 0x30, 0x2E, 0x20, 0x12, 0x21, 0x22, 0x23, 0x17, 0x24, 0x25, 0x26, // a..l
    0x32, 0x31, 0x18, 0x19, 0x10, 0x13, 0x1F, 0x14, 0x16, 0x2F, 0x11, 0x2D, 0x15, 0x2C, // m..z
    0x02, 0x03, 0x04, 0x05, 0x06, 0x07, 0x08, 0x09, 0x0A, 0x0B, // 1..0
    0x1C, 0x01, 0x0E, 0x0F, 0x39, 0x0C, 0x0D, 0x1A, 0x1B, 0x2B, 0x2B, 0x27, 0x28, 0x29, 0x33, 0x34, 0x35, 0x3A,
    0x3B, 0x3C, 0x3D, 0x3E, 0x3F, 0x40, 0x41, 0x42, 0x43, 0x44, 0x57, 0x58, // F1..F12
    0xB7, 0x46, 0, 0xD2, 0xC7, 0xC9, 0xD3, 0xCF, 0xD1, 0xCD, 0xCB, 0xD0, 0xC8, // print .. arrows
    0x45, 0xB5, 0x37, 0x4A, 0x4E, 0x9C, 0x4F, 0x50, 0x51, 0x4B, 0x4C, 0x4D, 0x47, 0x48, 0x49, 0x52, 0x53, // keypad
    0x56, 0xDD,
];
static MODIFIERS: [u8; 8] = [0x1D, 0x2A, 0x38, 0xDB, 0x9D, 0x36, 0xB8, 0xDC];

unsafe fn keyboard_report(prev: &mut [u8; 8], new: &[u8]) {
    let mut now = [0u8; 8];
    now[..new.len().min(8)].copy_from_slice(&new[..new.len().min(8)]);
    if now[2..].contains(&1) {
        return; // too many keys held for the keyboard to tell which
    }
    for (bit, &code) in MODIFIERS.iter().enumerate() {
        if (prev[0] ^ now[0]) & 1 << bit != 0 {
            input::key_event(code, now[0] & 1 << bit != 0);
        }
    }
    for (old, cur, down) in [(&*prev, &now, false), (&now, &*prev, true)] {
        for &u in old[2..].iter().filter(|&&u| u >= 4 && !cur[2..].contains(&u)) {
            if let Some(&code) = USAGE.get(u as usize).filter(|&&c| c != 0) {
                input::key_event(code, down);
            }
        }
    }
    *prev = now;
}

impl Xhci {
    /// Take in everything the controller has reported since last time.
    unsafe fn pump(&mut self) {
        loop {
            let t = self.events + self.ev_at as u64 * 16;
            let (status, control) = (r32(t + 8), r32(t + 12));
            if control & 1 != self.ev_cycle {
                break;
            }
            let code = status >> 24;
            match control >> 10 & 63 {
                33 => self.cmd_done = Some((code, control >> 24)),
                32 => {
                    let (slot, dci) = (control >> 24, control >> 16 & 31);
                    if dci == 1 {
                        self.ep0_done = Some(code);
                    } else {
                        self.report(slot, dci, code, status & 0xFF_FFFF);
                    }
                }
                34 => self.changed |= 1 << (r32(t) >> 24 & 63),
                _ => {}
            }
            self.ev_at = (self.ev_at + 1) % 256;
            if self.ev_at == 0 {
                self.ev_cycle ^= 1;
            }
        }
        w32(self.op + 4, 8);
        w32(self.rt + 0x20, 3);
        w64(self.rt + 0x38, self.events + self.ev_at as u64 * 16 | 8);
    }

    /// Run one controller command. Returns the slot number it reports.
    unsafe fn command(&mut self, param: u64, control: u32) -> Option<u32> {
        self.cmd_done = None;
        self.cmd.push(param, 0, control);
        w32(self.db, 0);
        for _ in 0..5000 {
            self.pump();
            if let Some((code, slot)) = self.cmd_done {
                return (code == 1).then_some(slot);
            }
            sched::ksleep_us(200);
        }
        None
    }

    /// One control request to a device, with up to a page of data.
    unsafe fn control(&mut self, d: &mut Device, setup: [u8; 8], buf: u64, input: bool) -> bool {
        let len = u16::from_le_bytes([setup[6], setup[7]]) as u32;
        self.ep0_done = None;
        let kind = if len == 0 { 0 } else if input { 3 } else { 2 };
        d.ep0.push(u64::from_le_bytes(setup), 8, 2 << 10 | 1 << 6 | kind << 16);
        if len != 0 {
            d.ep0.push(buf, len, 3 << 10 | (input as u32) << 16);
        }
        d.ep0.push(0, 0, 4 << 10 | ((len == 0 || !input) as u32) << 16 | 1 << 5);
        w32(self.db + 4 * d.slot as u64, 1);
        for _ in 0..5000 {
            self.pump();
            match self.ep0_done.take() {
                Some(1) => return true,
                Some(13) | None => {}
                Some(_) => {
                    // The device refused. Clear the endpoint so the next request can go.
                    self.command(0, 14 << 10 | d.slot << 24 | 1 << 16);
                    self.command(d.ep0.next(), 16 << 10 | d.slot << 24 | 1 << 16);
                    return false;
                }
            }
            sched::ksleep_us(200);
        }
        false
    }

    unsafe fn report(&mut self, slot: u32, dci: u32, code: u32, left: u32) {
        let Some(d) = self.devices.iter_mut().flatten().find(|d| d.slot == slot) else { return };
        let Some(h) = d.hids.iter_mut().flatten().find(|h| h.dci == dci) else { return };
        if code != 1 && code != 13 {
            log!("usb: device on port {} stopped answering (code {})", d.port, code);
            return;
        }
        let data = core::slice::from_raw_parts(h.buf as *const u8, h.len.saturating_sub(left) as usize);
        if h.kind == KEYBOARD {
            keyboard_report(&mut h.prev, data);
        } else if data.len() >= 3 {
            h.buttons = data[0] as u32;
            input::mouse_event(data[1] as i8 as i16, data[2] as i8 as i16, h.buttons);
        }
        h.ring.push(h.buf, h.len, 1 << 10 | 1 << 5 | 1 << 2);
        w32(self.db + 4 * slot as u64, dci);
    }

    unsafe fn forget(&mut self, port: u32) {
        for i in 0..self.devices.len() {
            if self.devices[i].as_ref().is_some_and(|d| d.port == port) {
                let d = self.devices[i].take().unwrap();
                for h in d.hids.iter().flatten() {
                    if h.kind == KEYBOARD {
                        keyboard_report(&mut { h.prev }, &[0; 8]); // let go of held keys
                    }
                }
                self.command(0, 10 << 10 | d.slot << 24);
                w64(self.dcbaa + 8 * d.slot as u64, 0);
                for h in d.hids.iter().flatten() {
                    free_page(h.ring.base);
                    free_page(h.buf);
                }
                free_page(d.ep0.base);
                free_page(d.out);
                free_page(d.inp);
                log!("usb: device on port {} unplugged", port);
            }
        }
    }

    /// Something was plugged into or pulled out of a port on the PC.
    unsafe fn port_changed(&mut self, port: u32) {
        let reg = self.op + 0x400 + 0x10 * (port as u64 - 1);
        // Bits that are safe to write back; the rest clear or disable when written.
        let keep = |v: u32| v & 0x0E00_C200;
        let mut sc = r32(reg);
        w32(reg, keep(sc) | sc & 0x00FE_0000);
        self.forget(port);
        if sc & 1 == 0 {
            return;
        }
        if sc & 2 == 0 {
            // USB 2 ports need a reset before the device will talk.
            w32(reg, keep(sc) | 1 << 4);
            for _ in 0..500 {
                sched::ksleep_us(1000);
                if r32(reg) & 1 << 21 != 0 {
                    break;
                }
            }
            sc = r32(reg);
            w32(reg, keep(sc) | sc & 0x00FE_0000);
            if sc & 3 != 3 {
                return;
            }
        }
        sched::ksleep_us(20_000);
        let speed = sc >> 10 & 15;
        if self.setup_device(port, speed).is_none() {
            log!("usb: could not set up the device on port {}", port);
        }
        self.changed &= !(1 << port);
    }

    unsafe fn setup_device(&mut self, port: u32, speed: u32) -> Option<()> {
        let free = self.devices.iter().position(|d| d.is_none())?;
        let slot = self.command(0, 9 << 10)?;
        let mut d = Device { slot, port, out: alloc_page()?, inp: alloc_page()?, ep0: Ring::new()?, hids: [None, None] };
        let buf = alloc_page()?;
        let ok = self.configure(&mut d, speed, buf);
        free_page(buf);
        // Keep the record either way, so that unplugging frees the slot.
        self.devices[free] = Some(d);
        ok
    }

    unsafe fn configure(&mut self, d: &mut Device, speed: u32, buf: u64) -> Option<()> {
        let c = self.ctx;
        let (slot_ctx, ep0_ctx) = (d.inp + c, d.inp + 2 * c);
        w64(self.dcbaa + 8 * d.slot as u64, d.out);
        let mut packet = match speed {
            2 | 1 => 8,
            3 => 64,
            _ => 512,
        };
        w32(d.inp + 4, 3);
        w32(slot_ctx, speed << 20 | 1 << 27);
        w32(slot_ctx + 4, d.port << 16);
        w32(ep0_ctx + 4, 3 << 1 | 4 << 3 | packet << 16);
        w64(ep0_ctx + 8, d.ep0.base | 1);
        w32(ep0_ctx + 16, 8);
        self.command(d.inp, 11 << 10 | d.slot << 24)?;

        // Device descriptor: first the 8 bytes every device can send at once.
        if !self.control(d, [0x80, 6, 0, 1, 0, 0, 8, 0], buf, true) {
            return None;
        }
        let first = *((buf + 7) as *const u8) as u32;
        if speed == 1 && first != packet && [16, 32, 64].contains(&first) {
            packet = first;
            w32(d.inp + 4, 2);
            w32(ep0_ctx + 4, 3 << 1 | 4 << 3 | packet << 16);
            self.command(d.inp, 13 << 10 | d.slot << 24)?;
        }
        if !self.control(d, [0x80, 6, 0, 1, 0, 0, 18, 0], buf, true) {
            return None;
        }
        let id = core::slice::from_raw_parts((buf + 8) as *const u8, 4);
        let (vendor, product) = (u16::from_le_bytes([id[0], id[1]]), u16::from_le_bytes([id[2], id[3]]));

        // Configuration: find keyboard and mouse interfaces and their endpoints.
        if !self.control(d, [0x80, 6, 0, 2, 0, 0, 9, 0], buf, true) {
            return None;
        }
        let total = (*((buf + 2) as *const u16)).min(1024);
        let [lo, hi] = total.to_le_bytes();
        if !self.control(d, [0x80, 6, 0, 2, 0, 0, lo, hi], buf, true) {
            return None;
        }
        let desc = core::slice::from_raw_parts(buf as *const u8, total as usize);
        let config = desc[5];
        let mut found: [(u8, u8, u8, u32, u8); 2] = [(0, 0, 0, 0, 0); 2]; // kind, interface, endpoint, packet, interval
        let (mut n, mut at, mut current) = (0, 0, None);
        while at + 2 <= desc.len() && desc[at] >= 2 && at + desc[at] as usize <= desc.len() {
            let e = &desc[at..at + desc[at] as usize];
            if e[1] == 4 && e.len() >= 9 {
                // Interface: class 3 (HID), subclass 1 (boot), protocol 1 or 2.
                current = (e[5] == 3 && e[6] == 1 && (e[7] == KEYBOARD || e[7] == MOUSE)).then_some((e[7], e[2]));
            } else if e[1] == 5 && e.len() >= 7 && e[2] & 0x80 != 0 && e[3] & 3 == 3 {
                if let Some((kind, iface)) = current.take() {
                    if n < 2 {
                        found[n] = (kind, iface, e[2] & 15, (u16::from_le_bytes([e[4], e[5]]) & 0x7FF) as u32, e[6]);
                        n += 1;
                    }
                }
            }
            at += e.len();
        }
        if n == 0 {
            log!("usb: port {}: device {:04x}:{:04x} is not a keyboard or mouse", d.port, vendor, product);
            return Some(());
        }
        if !self.control(d, [0, 9, config, 0, 0, 0, 0, 0], 0, false) {
            return None;
        }
        let mut add = 1;
        let mut last = 1;
        for &(kind, iface, ep, size, interval) in &found[..n] {
            // Boot protocol, and only report when something changes. A device
            // may refuse either; the defaults are then good enough.
            self.control(d, [0x21, 0x0B, 0, 0, iface, 0, 0, 0], 0, false);
            self.control(d, [0x21, 0x0A, 0, 0, iface, 0, 0, 0], 0, false);
            let dci = ep as u32 * 2 + 1;
            let ring = Ring::new()?;
            let h = Hid { kind, dci, buf: alloc_page()?, len: size.clamp(8, 64), prev: [0; 8], buttons: 0, ring };
            // How often to ask, as a power of two of 125 microseconds.
            let period = if speed >= 3 {
                (interval.clamp(1, 16) - 1) as u32
            } else {
                (interval.max(1) as u32 * 8).ilog2().clamp(3, 10)
            };
            let e = d.inp + (dci as u64 + 1) * c;
            w32(e, period << 16);
            w32(e + 4, 3 << 1 | 7 << 3 | size << 16);
            w64(e + 8, h.ring.base | 1);
            w32(e + 16, size | size << 16);
            add |= 1 << dci;
            last = last.max(dci);
            d.hids[if d.hids[0].is_none() { 0 } else { 1 }] = Some(h);
        }
        w32(d.inp + 4, add);
        w32(slot_ctx, speed << 20 | last << 27);
        self.command(d.inp, 12 << 10 | d.slot << 24)?;
        for h in d.hids.iter_mut().flatten() {
            h.ring.push(h.buf, h.len, 1 << 10 | 1 << 5 | 1 << 2);
            w32(self.db + 4 * d.slot as u64, h.dci);
            log!(
                "usb: {} {:04x}:{:04x} on port {}",
                if h.kind == KEYBOARD { "keyboard" } else { "mouse" }, vendor, product, d.port
            );
        }
        Some(())
    }
}

unsafe fn wait(reg: u64, mask: u32, want: u32, ms: u32) -> bool {
    for _ in 0..ms {
        if r32(reg) & mask == want {
            return true;
        }
        sched::ksleep_us(1000);
    }
    false
}

unsafe fn bring_up(f: &Found) -> Option<Xhci> {
    let cap = f.base;
    let op = cap + (r32(cap) & 0xFF) as u64;
    let (p1, p2, cc) = (r32(cap + 4), r32(cap + 8), r32(cap + 0x10));
    // Take the controller from the firmware, which may be using it for its
    // own keyboard support.
    let mut ext = (cc >> 16) as u64 * 4;
    while ext != 0 {
        let v = r32(cap + ext);
        if v & 0xFF == 1 {
            w32(cap + ext, v | 1 << 24);
            wait(cap + ext, 1 << 16, 0, 1000);
            w32(cap + ext + 4, r32(cap + ext + 4) & 0x1FFF_1FEE | 0xE000_0000);
        }
        let next = (v >> 8 & 0xFF) as u64 * 4;
        ext = if next == 0 { 0 } else { ext + next };
    }
    w32(op, r32(op) & !1);
    wait(op + 4, 1, 1, 100);
    w32(op, r32(op) | 2);
    if !wait(op, 2, 0, 1000) || !wait(op + 4, 1 << 11, 0, 1000) {
        log!("usb: the controller did not reset");
        return None;
    }
    if cc & 1 == 0 && crate::mem::FRAMES.lock().total > 3 << 30 {
        // It could be handed memory it cannot address.
        log!("usb: this controller only reaches the first 4 GiB of memory; not supported yet");
        return None;
    }
    let slots = (p1 & 0xFF).min(32);
    w32(op + 0x38, slots);
    let dcbaa = alloc_page()?;
    let scratch = (p2 >> 21 & 0x1F) << 5 | p2 >> 27;
    if scratch > 0 {
        if scratch as u64 > PAGE / 8 {
            return None;
        }
        let list = alloc_page()?;
        for i in 0..scratch as u64 {
            w64(list + 8 * i, alloc_page()?);
        }
        w64(dcbaa, list);
    }
    w64(op + 0x30, dcbaa);
    let cmd = Ring::new()?;
    w64(op + 0x18, cmd.base | 1);
    let (events, table) = (alloc_page()?, alloc_page()?);
    w64(table, events);
    w32(table + 8, 256);
    let rt = cap + (r32(cap + 0x18) & !0x1F) as u64;
    w32(rt + 0x28, 1);
    w64(rt + 0x38, events);
    w64(rt + 0x30, table);
    w32(rt + 0x24, 0);
    w32(rt + 0x20, 3);
    w32(op, r32(op) | 1 | 4);
    Some(Xhci {
        op,
        rt,
        db: cap + (r32(cap + 0x14) & !3) as u64,
        ctx: if cc & 4 != 0 { 64 } else { 32 },
        ports: (p1 >> 24).min(63),
        dcbaa,
        cmd,
        events,
        ev_at: 0,
        ev_cycle: 1,
        cmd_done: None,
        ep0_done: None,
        changed: 0,
        devices: [const { None }; 16],
    })
}

extern "sysv64" fn thread(_: u64) -> ! {
    unsafe {
        core::arch::asm!("sti");
        let f = FOUND.get().as_ref().unwrap();
        let Some(mut x) = bring_up(f) else {
            log!("usb: controller at {:02x}:{:02x}.{} could not be started", f.bus, f.devfn >> 3, f.devfn & 7);
            sched::exit_current()
        };
        log!("usb: controller with {} ports, {}", x.ports, if f.msi { "interrupt-driven" } else { "checked every millisecond" });
        // Power the ports, give devices a moment, then look at every port once.
        for port in 1..=x.ports {
            let reg = x.op + 0x400 + 0x10 * (port as u64 - 1);
            if r32(reg) & 1 << 9 == 0 {
                w32(reg, 1 << 9);
            }
        }
        sched::ksleep_us(100_000);
        x.changed = !1;
        loop {
            x.pump();
            while x.changed != 0 {
                let port = x.changed.trailing_zeros();
                x.changed &= !(1 << port);
                if port >= 1 && port <= x.ports {
                    x.port_changed(port);
                }
            }
            if !f.msi {
                sched::ksleep_us(1000);
                continue;
            }
            core::arch::asm!("cli");
            let seq = sched::prepare_block();
            if IRQ.swap(false, SeqCst) {
                sched::cancel_block(seq);
            } else {
                sched::schedule(false);
            }
            core::arch::asm!("sti");
        }
    }
}
