//! Diagnostic log on the first serial port, if the machine has one.
use crate::cpu::{inb, outb};
use crate::sync::SpinLock;
use core::fmt::{self, Write};

const PORT: u16 = 0x3F8;
pub struct Serial {
    present: bool,
}
static SERIAL: SpinLock<Serial> = SpinLock::new(Serial { present: false });

pub fn init() {
    unsafe {
        outb(PORT + 7, 0x5A); // scratch register: reads back only if a port exists
        if inb(PORT + 7) != 0x5A {
            return;
        }
        outb(PORT + 1, 0);
        outb(PORT + 3, 0x80);
        outb(PORT, 1); // 115200 baud
        outb(PORT + 1, 0);
        outb(PORT + 3, 3);
        outb(PORT + 2, 0xC7);
        outb(PORT + 4, 3);
    }
    SERIAL.lock().present = true;
}

impl Write for Serial {
    fn write_str(&mut self, s: &str) -> fmt::Result {
        if self.present {
            for b in s.bytes() {
                unsafe {
                    let mut tries = 0;
                    while inb(PORT + 5) & 0x20 == 0 && tries < 100_000 {
                        tries += 1;
                    }
                    outb(PORT, b);
                }
            }
        }
        Ok(())
    }
}
pub fn write(args: fmt::Arguments) {
    let mut s = SERIAL.lock();
    let _ = s.write_fmt(args);
    let _ = s.write_str("\n");
}
/// For the crash path, where the lock may be held by the code that crashed.
pub fn write_unlocked(args: fmt::Arguments) {
    let _ = Serial { present: true }.write_fmt(args);
}
#[macro_export]
macro_rules! log {
    ($($a:tt)*) => { $crate::serial::write(format_args!($($a)*)) };
}
