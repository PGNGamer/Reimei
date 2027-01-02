//! Sound, through an Intel High Definition Audio controller.
//!
//! The sound card plays, in a loop, a small ring of memory that is mapped
//! straight into the game. The game writes samples just ahead of the play
//! position, which it works out from the status page and the clock, so playing
//! sound costs no system call and the delay is whatever lead the game chooses.
//! Behind the play position the kernel wipes what was played, so a game that
//! stops writing falls silent instead of looping.
use crate::display::shared_ptr;
use crate::mem::{alloc_page, PAGE};
use crate::sched::{self, Thread};
use crate::sync::Global;
use crate::{cpu, log, paging, pci};
use alloc::vec::Vec;
use core::ptr::null_mut;
use core::sync::atomic::{AtomicPtr, AtomicU64, Ordering::SeqCst};

const RATE: u32 = 48_000;
const FRAMES: u64 = 4096; // the ring: 4 pages of 16-bit stereo
const PIECES: u64 = 16; // the card reports its position after each piece

struct Found {
    base: u64,
    msi: bool,
}
static FOUND: Global<Option<Found>> = Global::new();
static PAGES: Global<[u64; 4]> = Global::new();
/// Address of the playing stream's registers, once sound is running.
static STREAM: AtomicU64 = AtomicU64::new(0);
static LAST: AtomicU64 = AtomicU64::new(0);
static THREAD: AtomicPtr<Thread> = AtomicPtr::new(null_mut());

unsafe fn r8(a: u64) -> u8 {
    (a as *const u8).read_volatile()
}
unsafe fn r16(a: u64) -> u16 {
    (a as *const u16).read_volatile()
}
unsafe fn r32(a: u64) -> u32 {
    (a as *const u32).read_volatile()
}
unsafe fn w8(a: u64, v: u8) {
    (a as *mut u8).write_volatile(v)
}
unsafe fn w16(a: u64, v: u16) {
    (a as *mut u16).write_volatile(v)
}
unsafe fn w32(a: u64, v: u32) {
    (a as *mut u32).write_volatile(v)
}

/// During start-up: find a controller, map it, and set the ring aside.
pub unsafe fn find(apic_id: u32) {
    FOUND.set(None);
    PAGES.set([0; 4]);
    let mut pick: Option<(u32, u32)> = None;
    pci::find(|bus, devfn, class| {
        if class >> 8 == 0x0403 {
            // Prefer the one on the main board over a graphics card's HDMI sound.
            let intel = pci::read(bus, devfn, 0) & 0xFFFF == 0x8086;
            if pick.is_none() || intel {
                pick = Some((bus, devfn));
            }
            return intel;
        }
        false
    });
    let Some((bus, devfn)) = pick else { return };
    let Some((base, size)) = pci::bar0(bus, devfn) else { return };
    paging::map_device(base, size.clamp(0x4000, 0x10_0000), paging::UC);
    let msi = pci::enable(bus, devfn, apic_id, crate::arch::V_SOUND);
    let mut pages = [0; 4];
    for p in &mut pages {
        match alloc_page() {
            Some(a) => *p = a,
            None => return,
        }
    }
    PAGES.set(pages);
    FOUND.set(Some(Found { base, msi }));
}
/// The ring's pages, to map into a game; empty without sound.
pub unsafe fn pages() -> &'static [u64] {
    if FOUND.get().is_some() {
        PAGES.get()
    } else {
        &[]
    }
}
/// Wipe the ring when one program replaces another.
pub unsafe fn silence() {
    for &p in pages() {
        crate::mem::zero(p, PAGE);
    }
}
pub unsafe fn start() {
    match FOUND.get() {
        Some(_) => THREAD.store(sched::spawn_kernel(0, thread), SeqCst),
        None => log!("sound: no HD Audio controller"),
    }
}

/// The card finished a piece of the ring (or the fallback timer fired): note
/// the play position for games and wipe what was just played.
pub unsafe fn irq() {
    let sd = STREAM.load(SeqCst);
    if sd == 0 {
        return;
    }
    w8(sd + 3, r8(sd + 3));
    let at = (r32(sd + 4) as u64 / 4) % FRAMES;
    let s = &*shared_ptr();
    let last = LAST.swap(at, SeqCst);
    let played = (at + FRAMES - last) % FRAMES;
    let pages = PAGES.get();
    for i in 0..played {
        let f = (last + i) % FRAMES;
        ((pages[(f / 1024) as usize] + f % 1024 * 4) as *mut u32).write_volatile(0);
    }
    // Clock first, then the count; readers check the clock did not change.
    s.audio_tsc.store(cpu::rdtsc(), SeqCst);
    s.audio_played.fetch_add(played, SeqCst);
}

struct Codec {
    base: u64,
    corb: u64,
    rirb: u64,
    rp: u16,
    addr: u32,
}
impl Codec {
    /// Send one command to the codec chip and return its answer.
    unsafe fn verb(&mut self, node: u32, verb: u32) -> u32 {
        let wp = (r16(self.base + 0x48) + 1) % 256;
        ((self.corb + wp as u64 * 4) as *mut u32).write_volatile(self.addr << 28 | node << 20 | verb);
        w16(self.base + 0x48, wp);
        for _ in 0..20_000 {
            if r16(self.base + 0x58) & 0xFF != self.rp {
                self.rp = (self.rp + 1) % 256;
                w8(self.base + 0x5D, 5); // answer taken; lets the next one through
                return ((self.rirb + self.rp as u64 * 8) as *const u32).read_volatile();
            }
            cpu::delay_us(5);
        }
        0
    }
    unsafe fn param(&mut self, node: u32, id: u32) -> u32 {
        self.verb(node, 0xF00 << 8 | id)
    }
    /// The nodes this node can take sound from.
    unsafe fn inputs(&mut self, node: u32) -> Vec<u32> {
        let mut out = Vec::new();
        let len = self.param(node, 0x0E);
        let (count, long) = (len & 0x7F, len & 0x80 != 0);
        let (per, bits) = if long { (2, 16) } else { (4, 8) };
        let mut i = 0;
        while i < count {
            let word = self.verb(node, 0xF02 << 8 | i);
            for k in 0..per.min(count - i) {
                let e = word >> (k * bits) & ((1 << bits) - 1);
                let (id, range) = (e & ((1 << (bits - 1)) - 1), e >> (bits - 1) != 0);
                match out.last() {
                    Some(&prev) if range => out.extend(prev + 1..=id),
                    _ => out.push(id),
                }
            }
            i += per;
        }
        out
    }
    /// A route from `node` back to a digital-to-analogue converter, as
    /// (node, which input to use) hops.
    unsafe fn route(&mut self, node: u32, depth: u32, path: &mut Vec<(u32, u32)>) -> bool {
        let kind = self.param(node, 9) >> 20 & 15;
        if kind == 0 {
            path.push((node, 0));
            return true;
        }
        if depth == 0 || !matches!(kind, 2..=4) {
            return false;
        }
        for (i, input) in self.inputs(node).into_iter().enumerate() {
            path.push((node, i as u32));
            if self.route(input, depth - 1, path) {
                return true;
            }
            path.pop();
        }
        false
    }
    /// Open every hop of a route and set it to normal volume.
    unsafe fn open(&mut self, group: u32, path: &[(u32, u32)]) {
        for &(node, input) in path {
            let caps = self.param(node, 9);
            let kind = caps >> 20 & 15;
            self.verb(node, 0x705 << 8);
            let gain = |c: &mut Codec, id: u32| {
                let own = if caps & 8 != 0 { c.param(node, id) } else { 0 };
                (if own != 0 { own } else { c.param(group, id) }) & 0x7F
            };
            if caps & 4 != 0 {
                let g = gain(self, 0x12);
                self.verb(node, 3 << 16 | 0xB000 | g);
            }
            if kind == 2 {
                // A mixer: open the input on the route, keep the others shut.
                let count = self.param(node, 0x0E) & 0x7F;
                let g = if caps & 2 != 0 { gain(self, 0x0D) } else { 0 };
                for i in 0..count {
                    self.verb(node, 3 << 16 | 0x7000 | i << 8 | if i == input { g } else { 0x80 });
                }
            } else if kind != 0 && self.param(node, 0x0E) & 0x7F > 1 {
                self.verb(node, 0x701 << 8 | input);
            }
            if kind == 0 {
                self.verb(node, 0x706 << 8 | 0x10); // listen to stream 1
                self.verb(node, 2 << 16 | 0x0011); // 48 kHz, 16 bits, stereo
            }
        }
    }
}

unsafe fn wait(mut done: impl FnMut() -> bool) -> bool {
    for _ in 0..1000 {
        if done() {
            return true;
        }
        sched::ksleep_us(200);
    }
    false
}

unsafe fn bring_up(f: &Found) -> Option<u32> {
    let b = f.base;
    w32(b + 8, r32(b + 8) & !1);
    wait(|| r32(b + 8) & 1 == 0);
    w32(b + 8, r32(b + 8) | 1);
    if !wait(|| r32(b + 8) & 1 == 1) {
        return None;
    }
    sched::ksleep_us(5000);
    let present = r16(b + 0x0E);

    // The two command queues to the codec chips.
    let (corb, rirb) = (alloc_page()?, alloc_page()?);
    w8(b + 0x4C, 0);
    w8(b + 0x5C, 0);
    w8(b + 0x4E, 2);
    w8(b + 0x5E, 2);
    w32(b + 0x40, corb as u32);
    w32(b + 0x44, (corb >> 32) as u32);
    w32(b + 0x50, rirb as u32);
    w32(b + 0x54, (rirb >> 32) as u32);
    w16(b + 0x48, 0);
    w16(b + 0x4A, 0x8000);
    wait(|| r16(b + 0x4A) & 0x8000 != 0);
    w16(b + 0x4A, 0);
    wait(|| r16(b + 0x4A) & 0x8000 == 0);
    w16(b + 0x58, 0x8000);
    w16(b + 0x5A, 0xFF);
    w8(b + 0x4C, 2);
    w8(b + 0x5C, 2);

    // Find every way out (speaker, headphones, line out) and route it to a converter.
    let mut outputs = 0;
    for addr in (0..15).filter(|a| present & 1 << a != 0) {
        let mut c = Codec { base: b, corb, rirb, rp: (r16(b + 0x58) & 0xFF), addr };
        let groups = c.param(0, 4);
        for group in (groups >> 16 & 0xFF)..(groups >> 16 & 0xFF) + (groups & 0xFF) {
            if c.param(group, 5) & 0xFF != 1 {
                continue;
            }
            c.verb(group, 0x705 << 8);
            sched::ksleep_us(10_000);
            let nodes = c.param(group, 4);
            for node in (nodes >> 16 & 0xFF)..(nodes >> 16 & 0xFF) + (nodes & 0xFF) {
                if c.param(node, 9) >> 20 & 15 != 4 || c.param(node, 0x0C) & 0x10 == 0 {
                    continue;
                }
                let config = c.verb(node, 0xF1C << 8);
                let device = config >> 20 & 15;
                if config >> 30 == 1 || device > 2 {
                    continue; // nothing wired to it, or not a sound output
                }
                let mut path = Vec::new();
                if !c.route(node, 5, &mut path) {
                    continue;
                }
                c.open(group, &path);
                c.verb(node, 0x707 << 8 | if device == 2 { 0xC0 } else { 0x40 });
                if c.param(node, 0x0C) & 1 << 16 != 0 {
                    c.verb(node, 0x70C << 8 | 2); // switch on the speaker amplifier
                }
                outputs += 1;
            }
        }
    }
    if outputs == 0 {
        return None;
    }

    // The first playback stream: loop over the ring, report after each piece.
    let sd = b + 0x80 + 0x20 * (r16(b) as u64 >> 8 & 15);
    w32(sd, 0);
    w32(sd, 1);
    wait(|| r32(sd) & 1 == 1);
    w32(sd, 0);
    wait(|| r32(sd) & 1 == 0);
    let list = alloc_page()?;
    let pages = PAGES.get();
    let piece = FRAMES * 4 / PIECES;
    for i in 0..PIECES {
        let e = list + i * 16;
        ((e) as *mut u64).write_volatile(pages[(i * piece / PAGE) as usize] + i * piece % PAGE);
        w32(e + 8, piece as u32);
        w32(e + 12, 1);
    }
    w32(sd + 8, (FRAMES * 4) as u32);
    w16(sd + 0x0C, PIECES as u16 - 1);
    w16(sd + 0x12, 0x0011);
    w32(sd + 0x18, list as u32);
    w32(sd + 0x1C, (list >> 32) as u32);
    w32(sd, 1 << 20);
    w32(b + 0x20, 1 << 31 | 1 << (r16(b) >> 8 & 15));
    let s = shared_ptr();
    (*s).audio_frames = FRAMES as u32;
    (*s).audio_tsc.store(cpu::rdtsc(), SeqCst);
    STREAM.store(sd, SeqCst);
    w32(sd, 1 << 20 | 1 << 2 | 1 << 1);
    (*s).audio_rate = RATE;
    Some(outputs)
}

extern "sysv64" fn thread(_: u64) -> ! {
    unsafe {
        core::arch::asm!("sti");
        let f = FOUND.get().as_ref().unwrap();
        match bring_up(f) {
            Some(n) => log!("sound: playing to {} output{}, {} Hz", n, if n == 1 { "" } else { "s" }, RATE),
            None => {
                log!("sound: found a controller but no output it can use");
                sched::exit_current()
            }
        }
        if f.msi {
            sched::exit_current();
        }
        // No interrupt from this card: look at it every 2 ms instead.
        loop {
            sched::ksleep_us(2000);
            core::arch::asm!("cli");
            irq();
            core::arch::asm!("sti");
        }
    }
}
