//! Spinlocks. Taking one always turns interrupts off on this core. That gives
//! the kernel a simple rule: wherever interrupts are on, no lock is held, so the
//! scheduler may switch threads there.
use core::cell::UnsafeCell;
use core::ops::{Deref, DerefMut};
use core::sync::atomic::{AtomicBool, Ordering};

pub struct SpinLock<T> {
    locked: AtomicBool,
    value: UnsafeCell<T>,
}
unsafe impl<T> Sync for SpinLock<T> {}
unsafe impl<T> Send for SpinLock<T> {}

pub struct Guard<'a, T> {
    lock: &'a SpinLock<T>,
    irq: bool,
}

impl<T> SpinLock<T> {
    pub const fn new(value: T) -> Self {
        SpinLock { locked: AtomicBool::new(false), value: UnsafeCell::new(value) }
    }
    #[inline]
    pub fn lock(&self) -> Guard<'_, T> {
        let irq = irq_save();
        while self.locked.compare_exchange_weak(false, true, Ordering::Acquire, Ordering::Relaxed).is_err() {
            while self.locked.load(Ordering::Relaxed) {
                core::hint::spin_loop();
            }
        }
        Guard { lock: self, irq }
    }
}
impl<T> Deref for Guard<'_, T> {
    type Target = T;
    fn deref(&self) -> &T {
        unsafe { &*self.lock.value.get() }
    }
}
impl<T> DerefMut for Guard<'_, T> {
    fn deref_mut(&mut self) -> &mut T {
        unsafe { &mut *self.lock.value.get() }
    }
}
impl<T> Drop for Guard<'_, T> {
    #[inline]
    fn drop(&mut self) {
        self.lock.locked.store(false, Ordering::Release);
        irq_restore(self.irq);
    }
}

/// Turn interrupts off; returns whether they were on.
#[inline]
pub fn irq_save() -> bool {
    let f: u64;
    unsafe { core::arch::asm!("pushfq", "pop {}", "cli", out(reg) f) };
    f & 0x200 != 0
}
#[inline]
pub fn irq_restore(on: bool) {
    if on {
        unsafe { core::arch::asm!("sti") };
    }
}

/// A value set once during start-up and then shared. The caller keeps to the
/// rule written next to each use.
pub struct Global<T>(UnsafeCell<core::mem::MaybeUninit<T>>);
unsafe impl<T> Sync for Global<T> {}
impl<T> Global<T> {
    pub const fn new() -> Self {
        Global(UnsafeCell::new(core::mem::MaybeUninit::uninit()))
    }
    pub unsafe fn set(&self, v: T) {
        (*self.0.get()).write(v);
    }
    #[allow(clippy::mut_from_ref)]
    pub unsafe fn get(&self) -> &mut T {
        (*self.0.get()).assume_init_mut()
    }
}
