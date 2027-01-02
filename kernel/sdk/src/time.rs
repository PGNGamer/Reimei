//! The clock is the CPU's cycle counter, read without a system call.
use crate::{abi::sys, shared, syscall};

#[inline]
pub fn now() -> u64 {
    unsafe { core::arch::x86_64::_rdtsc() }
}
#[inline]
pub fn hz() -> u64 {
    shared().tsc_hz
}
pub fn from_us(us: u64) -> u64 {
    (us as u128 * hz() as u128 / 1_000_000) as u64
}
pub fn to_us(ticks: u64) -> u64 {
    (ticks as u128 * 1_000_000 / hz() as u128) as u64
}
/// Sleep until the clock reaches `deadline`. The core is free meanwhile.
pub fn sleep_until(deadline: u64) {
    unsafe { syscall(sys::SLEEP_UNTIL, deadline, 0, 0) };
}
pub fn sleep_us(us: u64) {
    sleep_until(now() + from_us(us));
}
/// Sleep most of the way, then watch the clock for the last stretch. Use this
/// to start each frame on time.
pub fn sleep_until_exact(deadline: u64) {
    let margin = from_us(150);
    if deadline > now() + margin {
        sleep_until(deadline - margin);
    }
    while now() < deadline {
        core::hint::spin_loop();
    }
}
