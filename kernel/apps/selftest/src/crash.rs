//! Tries to overwrite kernel memory. The kernel must stop this program and
//! carry on to the home screen.
#![no_std]
#![no_main]
use reimei_sdk::log;

fn main() {
    log!("crashtest: writing to kernel memory");
    unsafe { (0x20_0000 as *mut u64).write_volatile(0xDEAD) };
    log!("crashtest: NOT STOPPED");
}
reimei_sdk::entry!(main);
