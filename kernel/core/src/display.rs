//! Putting frames on the screen.
//!
//! A game draws into one of three buffers and hands it over with `present`,
//! which returns at once. A kernel thread on the system core copies the newest
//! buffer to the screen. The game never waits for the copy, and a frame that is
//! overtaken by a newer one is dropped instead of shown late.
use crate::cpu::rdtsc;
use crate::sched::{self, Thread};
use crate::sync::Global;
use crate::uefi::Screen;
use alloc::vec::Vec;
use core::fmt::Write;
use core::ptr::null_mut;
use core::sync::atomic::{AtomicBool, AtomicPtr, AtomicU32, AtomicU64, Ordering::SeqCst};
use reimei_abi::{Shared, BUFFERS, BUF_FREE, BUF_QUEUED, ERR_AGAIN, ERR_INVALID, OK};

#[derive(Clone, Copy)]
pub struct Plan {
    /// The size games are drawn at, and how much that is scaled up.
    pub w: usize,
    pub h: usize,
    pub scale: usize,
    /// The screen's own size, which a program can ask to draw at instead.
    pub full: (usize, usize),
    /// Bytes from one buffer to the next.
    pub stride: u64,
}
pub struct Display {
    pub screen: Option<Screen>,
    pub plan: Plan,
    pub buffers: u64,
    line: Vec<u32>,
}
pub static DISPLAY: Global<Display> = Global::new();
static READY: AtomicBool = AtomicBool::new(false);
static SHARED: AtomicPtr<Shared> = AtomicPtr::new(null_mut());
static PENDING: AtomicU32 = AtomicU32::new(0);
/// The running program draws at the screen's own size.
static FULL: AtomicBool = AtomicBool::new(false);
static SUBMIT: [AtomicU64; BUFFERS] = [const { AtomicU64::new(0) }; BUFFERS];
pub static PRESENTER: AtomicPtr<Thread> = AtomicPtr::new(null_mut());

/// Games are drawn by the CPU for now, so large screens are drawn at half or a
/// third of their size and scaled up.
pub fn plan(screen: &Option<Screen>) -> Plan {
    let (w, h, scale) = match screen {
        None => (640, 360, 1),
        Some(s) => {
            let scale = if s.width > 2560 { 3 } else if s.width > 1280 { 2 } else { 1 };
            (s.width / scale, s.height / scale, scale)
        }
    };
    let full = screen.as_ref().map_or((w, h), |s| (s.width, s.height));
    Plan { w, h, scale, full, stride: ((full.0 * full.1 * 4) as u64).next_multiple_of(crate::mem::BLOCK) }
}

pub unsafe fn init(screen: Option<Screen>, plan: Plan, buffers: u64) {
    if let Some(s) = &screen {
        for y in 0..s.height {
            core::ptr::write_bytes((s.base as *mut u32).add(y * s.stride), 0, s.width);
        }
    }
    let mut line = Vec::new();
    line.resize(plan.full.0, 0u32);
    DISPLAY.set(Display { screen, plan, buffers, line });
    SHARED.store(crate::mem::alloc_block().expect("memory") as *mut Shared, SeqCst);
    READY.store(true, SeqCst);
}
pub fn shared() -> &'static Shared {
    unsafe { &*SHARED.load(SeqCst) }
}
pub fn shared_ptr() -> *mut Shared {
    SHARED.load(SeqCst)
}

/// Forget any frame of the program that just ended, and go back to the game size.
pub unsafe fn reset() {
    PENDING.store(0, SeqCst);
    for b in &shared().buf_state {
        b.store(BUF_FREE, SeqCst);
    }
    set_size(false);
}

unsafe fn set_size(full: bool) {
    let p = DISPLAY.get().plan;
    let (w, h) = if full { p.full } else { (p.w, p.h) };
    FULL.store(full, SeqCst);
    (*shared_ptr()).width = w as u32;
    (*shared_ptr()).height = h as u32;
}
/// Change the size the running program draws at. Only while none of its frames
/// is on its way to the screen, because a waiting frame has the old size.
pub unsafe fn full_res(on: u64) -> i64 {
    if on > 1 {
        return ERR_INVALID;
    }
    if shared().buf_state.iter().any(|b| b.load(SeqCst) != BUF_FREE) {
        return ERR_AGAIN;
    }
    set_size(on == 1);
    OK
}

pub unsafe fn present(i: u64) -> i64 {
    let s = shared();
    if i >= BUFFERS as u64 || s.buf_state[i as usize].load(SeqCst) != BUF_FREE {
        return ERR_INVALID;
    }
    s.buf_state[i as usize].store(BUF_QUEUED, SeqCst);
    SUBMIT[i as usize].store(rdtsc(), SeqCst);
    let old = PENDING.swap(i as u32 + 1, SeqCst);
    if old != 0 {
        s.buf_state[old as usize - 1].store(BUF_FREE, SeqCst);
        s.dropped.fetch_add(1, SeqCst);
    }
    sched::wake_kernel(PRESENTER.load(SeqCst));
    OK
}

unsafe fn copy_to_screen(i: usize) {
    let d = DISPLAY.get();
    let Some(sc) = d.screen else { return };
    let p = d.plan;
    let (w, h, scale) = if FULL.load(SeqCst) { (p.full.0, p.full.1, 1) } else { (p.w, p.h, p.scale) };
    let src = (d.buffers + i as u64 * p.stride) as *const u32;
    let dst = sc.base as *mut u32;
    for y in 0..h {
        let row = src.add(y * w);
        if scale == 1 && !sc.swap_rb {
            core::ptr::copy_nonoverlapping(row, dst.add(y * sc.stride), w);
            continue;
        }
        for x in 0..w {
            let mut px = *row.add(x);
            if sc.swap_rb {
                px = px & 0xFF00_FF00 | (px & 0xFF) << 16 | px >> 16 & 0xFF;
            }
            for k in 0..scale {
                *d.line.get_unchecked_mut(x * scale + k) = px;
            }
        }
        for k in 0..scale {
            core::ptr::copy_nonoverlapping(d.line.as_ptr(), dst.add((y * scale + k) * sc.stride), w * scale);
        }
    }
}

pub extern "sysv64" fn presenter(_: u64) -> ! {
    unsafe {
        loop {
            core::arch::asm!("cli");
            let seq = sched::prepare_block();
            let p = PENDING.swap(0, SeqCst);
            if p == 0 {
                sched::schedule(false);
                continue;
            }
            sched::cancel_block(seq);
            core::arch::asm!("sti");
            let i = p as usize - 1;
            copy_to_screen(i);
            let s = shared();
            let now = rdtsc();
            s.last_present_cycles.store(now - SUBMIT[i].load(SeqCst), SeqCst);
            s.last_shown_tsc.store(now, SeqCst);
            s.buf_state[i].store(BUF_FREE, SeqCst);
            s.shown.fetch_add(1, SeqCst);
            sched::futex_wake(&s.shown as *const _ as u64, u64::MAX);
        }
    }
}

static FONT: &[u8] = include_bytes!("../../sdk/assets/font.bin");

struct Text {
    buf: [u8; 600],
    len: usize,
}
impl Write for Text {
    fn write_str(&mut self, s: &str) -> core::fmt::Result {
        for b in s.bytes() {
            if self.len < self.buf.len() {
                self.buf[self.len] = b;
                self.len += 1;
            }
        }
        Ok(())
    }
}

/// Last words, straight onto the screen. Used when the kernel itself fails.
pub unsafe fn panic_screen(args: core::fmt::Arguments) {
    if !READY.load(SeqCst) {
        return;
    }
    let Some(sc) = DISPLAY.get().screen else { return };
    let mut t = Text { buf: [0; 600], len: 0 };
    let _ = write!(t, "Reimei stopped\n\n{}\n\nHold the power button to switch off.", args);
    let dst = sc.base as *mut u32;
    for y in 0..sc.height {
        for x in 0..sc.width {
            *dst.add(y * sc.stride + x) = 0x0010_1828;
        }
    }
    let size = if sc.width >= 1280 { 2 } else { 1 };
    let cols = (sc.width / (8 * size)).saturating_sub(4).max(1);
    let (mut cx, mut cy) = (0, 0);
    for &ch in &t.buf[..t.len] {
        if ch == b'\n' || cx >= cols {
            cx = 0;
            cy += 1;
            if ch == b'\n' {
                continue;
            }
        }
        let g = (ch.clamp(32, 126) - 32) as usize * 16;
        for row in 0..16 {
            for col in 0..8 {
                if FONT[g + row] & 0x80 >> col != 0 {
                    for k in 0..size * size {
                        let px = (2 + cx) * 8 * size + col * size + k % size;
                        let py = (2 + cy) * 16 * size + row * size + k / size;
                        if px < sc.width && py < sc.height {
                            *dst.add(py * sc.stride + px) = 0x00FF_FFFF;
                        }
                    }
                }
            }
        }
        cx += 1;
    }
}
