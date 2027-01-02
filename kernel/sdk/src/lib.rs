//! What a Reimei game is built on: system calls, threads, locks, frames, input.
#![no_std]

extern crate alloc;

pub mod files;
pub mod gfx;
mod heap;
mod mem;
pub mod input;
pub mod math;
pub mod sync;
pub mod thread;
pub mod time;

pub use reimei_abi as abi;
use abi::{sys, Shared};
use core::fmt::{self, Write};

/// Ask the kernel for something. The kernel may change every register the
/// calling convention lets a function change, vector registers included.
#[inline(always)]
pub unsafe fn syscall(nr: u64, a0: u64, a1: u64, a2: u64) -> i64 {
    let r: i64;
    core::arch::asm!(
        "syscall",
        inlateout("rax") nr => r,
        inlateout("rdi") a0 => _,
        inlateout("rsi") a1 => _,
        inlateout("rdx") a2 => _,
        clobber_abi("sysv64"),
        options(nostack)
    );
    r
}

#[inline(always)]
pub unsafe fn syscall4(nr: u64, a0: u64, a1: u64, a2: u64, a3: u64) -> i64 {
    let r: i64;
    core::arch::asm!(
        "syscall",
        inlateout("rax") nr => r,
        inlateout("rdi") a0 => _,
        inlateout("rsi") a1 => _,
        inlateout("rdx") a2 => _,
        inlateout("r10") a3 => _,
        clobber_abi("sysv64"),
        options(nostack)
    );
    r
}

/// The status page the kernel keeps up to date: clock speed, screen, input.
#[inline]
pub fn shared() -> &'static Shared {
    unsafe { &*(abi::SHARED_VA as *const Shared) }
}

/// A fixed-size text buffer, for formatting without allocating.
pub struct Text<const N: usize> {
    buf: [u8; N],
    len: usize,
}
impl<const N: usize> Text<N> {
    pub const fn new() -> Self {
        Text { buf: [0; N], len: 0 }
    }
    pub fn as_str(&self) -> &str {
        unsafe { core::str::from_utf8_unchecked(&self.buf[..self.len]) }
    }
}
impl<const N: usize> Default for Text<N> {
    fn default() -> Self {
        Self::new()
    }
}
impl<const N: usize> Write for Text<N> {
    fn write_str(&mut self, s: &str) -> fmt::Result {
        for &b in s.as_bytes() {
            if self.len < N && b.is_ascii() {
                self.buf[self.len] = b;
                self.len += 1;
            }
        }
        Ok(())
    }
}
#[macro_export]
macro_rules! text {
    ($($a:tt)*) => {{
        let mut t = $crate::Text::<160>::new();
        let _ = core::fmt::Write::write_fmt(&mut t, format_args!($($a)*));
        t
    }};
}

pub fn log_str(s: &str) {
    unsafe { syscall(sys::LOG, s.as_ptr() as u64, s.len() as u64, 0) };
}
pub fn log_fmt(a: fmt::Arguments) {
    let mut t = Text::<380>::new();
    let _ = t.write_fmt(a);
    log_str(t.as_str());
}
/// Write a line to the kernel's diagnostic log.
#[macro_export]
macro_rules! log {
    ($($a:tt)*) => { $crate::log_fmt(format_args!($($a)*)) };
}

/// End this program and return to the home screen.
pub fn exit(code: i64) -> ! {
    unsafe { syscall(sys::EXIT, code as u64, 0, 0) };
    loop {}
}
/// Replace this program with another one from the list in `shared().apps`.
pub fn launch(index: usize) -> ! {
    unsafe { syscall(sys::LAUNCH, index as u64, 0, 0) };
    exit(1)
}
pub fn app_name(index: usize) -> &'static str {
    let n = &shared().apps[index].name;
    let len = n.iter().position(|&c| c == 0).unwrap_or(n.len());
    core::str::from_utf8(&n[..len]).unwrap_or("?")
}

/// Name the function the program starts in: `reimei_sdk::entry!(main);`
#[macro_export]
macro_rules! entry {
    ($f:path) => {
        #[no_mangle]
        fn reimei_main() {
            $f()
        }
    };
}
#[no_mangle]
pub extern "C" fn _start(_arg: u64) -> ! {
    extern "Rust" {
        fn reimei_main();
    }
    unsafe { reimei_main() };
    exit(0)
}

#[panic_handler]
fn panic(info: &core::panic::PanicInfo) -> ! {
    log!("stopped: {}", info);
    exit(101)
}

// Programs are compiled with the ordinary x86-64 ELF settings (so that they get
// hardware floating point) but link against no system library. These stand in
// for the pieces that library would supply.
#[no_mangle]
extern "C" fn rust_eh_personality() {}
#[no_mangle]
extern "C" fn _Unwind_Resume() -> ! {
    exit(102)
}
