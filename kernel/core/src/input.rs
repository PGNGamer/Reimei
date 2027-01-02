//! Keyboard and mouse events, and the PC's PS/2 controller.
//!
//! Every event is stamped with the CPU clock inside the interrupt handler and
//! written to the page shared with the game, so a game can measure exactly how
//! old an input is when its frame reaches the screen. USB devices (usb.rs) feed
//! the same events.
use crate::cpu::{inb, outb, rdtsc};
use crate::display::{shared, shared_ptr};
use crate::{log, sched};
use core::sync::atomic::{AtomicBool, AtomicU8, AtomicUsize, Ordering::SeqCst};
use reimei_abi::{InputEvent, EVENTS, EV_BUTTON, EV_KEY, EV_MOUSE};

static EXT: AtomicBool = AtomicBool::new(false);
static PKT: [AtomicU8; 3] = [const { AtomicU8::new(0) }; 3];
static PKT_LEN: AtomicUsize = AtomicUsize::new(0);

unsafe fn wait_in() {
    for _ in 0..100_000 {
        if inb(0x64) & 2 == 0 {
            return;
        }
    }
}
unsafe fn cmd(c: u8) {
    wait_in();
    outb(0x64, c);
}
unsafe fn data(d: u8) {
    wait_in();
    outb(0x60, d);
}
unsafe fn read() -> Option<u8> {
    for _ in 0..100_000 {
        if inb(0x64) & 1 != 0 {
            return Some(inb(0x60));
        }
    }
    None
}
unsafe fn flush() {
    for _ in 0..64 {
        if inb(0x64) & 1 == 0 {
            break;
        }
        inb(0x60);
    }
}
unsafe fn mouse(b: u8) {
    cmd(0xD4);
    data(b);
    read();
}

pub unsafe fn init() {
    if inb(0x64) == 0xFF {
        log!("input: no PS/2 controller on this machine");
        return;
    }
    cmd(0xAD);
    cmd(0xA7);
    flush();
    cmd(0x20);
    let config = (read().unwrap_or(0x45) | 0x43) & !0x30; // both interrupts on, scan code set 1
    cmd(0x60);
    data(config);
    cmd(0xAE);
    cmd(0xA8);
    mouse(0xF6);
    mouse(0xF4);
    flush();
}

unsafe fn push(kind: u16, code: u16, value: i16, value2: i16) {
    // Both the PS/2 interrupt and the USB thread come through here.
    let irq = crate::sync::irq_save();
    let s = shared();
    let seq = s.input_seq.load(SeqCst);
    let slot = &raw mut (*shared_ptr()).events[seq as usize % EVENTS];
    slot.write_volatile(InputEvent { tsc: rdtsc(), kind, code, value, value2 });
    s.input_seq.store(seq.wrapping_add(1), SeqCst);
    sched::futex_wake(&s.input_seq as *const _ as u64, u64::MAX);
    crate::sync::irq_restore(irq);
}

/// A key went down or up. `code` is a set-1 scan code, plus 0x80 for the
/// extended keys.
pub unsafe fn key_event(code: u8, down: bool) {
    let word = &shared().keys[code as usize >> 5];
    let bit = 1u32 << (code & 31);
    if (word.load(SeqCst) & bit != 0) == down {
        return; // auto-repeat
    }
    if down {
        word.fetch_or(bit, SeqCst);
    } else {
        word.fetch_and(!bit, SeqCst);
    }
    push(EV_KEY, code as u16, down as i16, 0);
    if down && code == reimei_abi::key::F12 {
        crate::user::go_home();
    }
}

/// The mouse moved (down is positive) or its buttons changed.
pub unsafe fn mouse_event(dx: i16, dy: i16, buttons: u32) {
    let s = shared();
    if dx != 0 || dy != 0 {
        s.mouse_x.fetch_add(dx as i32, SeqCst);
        s.mouse_y.fetch_add(dy as i32, SeqCst);
        push(EV_MOUSE, 0, dx, dy);
    }
    let old = s.buttons.swap(buttons & 7, SeqCst);
    for i in 0..3 {
        if (old ^ buttons) & 1 << i != 0 {
            push(EV_BUTTON, i, (buttons >> i & 1) as i16, 0);
        }
    }
}

unsafe fn key_byte(b: u8) {
    if b == 0xE0 {
        EXT.store(true, SeqCst);
        return;
    }
    if b == 0xE1 {
        return;
    }
    let code = b & 0x7F | if EXT.swap(false, SeqCst) { 0x80 } else { 0 };
    key_event(code, b & 0x80 == 0);
}

unsafe fn mouse_byte(b: u8) {
    let n = PKT_LEN.load(SeqCst);
    if n == 0 && b & 8 == 0 {
        return; // not the start of a packet
    }
    PKT[n].store(b, SeqCst);
    if n < 2 {
        PKT_LEN.store(n + 1, SeqCst);
        return;
    }
    PKT_LEN.store(0, SeqCst);
    let flags = PKT[0].load(SeqCst);
    if flags & 0xC0 != 0 {
        return;
    }
    let dx = PKT[1].load(SeqCst) as i16 - if flags & 0x10 != 0 { 256 } else { 0 };
    let dy = -(b as i16 - if flags & 0x20 != 0 { 256 } else { 0 });
    mouse_event(dx, dy, flags as u32);
}

pub unsafe fn irq() {
    for _ in 0..32 {
        let st = inb(0x64);
        if st & 1 == 0 {
            break;
        }
        let b = inb(0x60);
        if st & 0x20 != 0 {
            mouse_byte(b)
        } else {
            key_byte(b)
        }
    }
}
