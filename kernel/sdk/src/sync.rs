//! Waiting and locks.
use crate::{abi::sys, syscall};
use core::cell::UnsafeCell;
use core::ops::{Deref, DerefMut};
use core::sync::atomic::{AtomicU32, Ordering::SeqCst};

/// Sleep while `*word == expected`, until woken or until `deadline` on the
/// clock (0 = no limit). May also return early for no reason; check again.
pub fn wait(word: &AtomicU32, expected: u32, deadline: u64) -> i64 {
    unsafe { syscall(sys::WAIT, word as *const _ as u64, expected as u64, deadline) }
}
/// Wake up to `count` threads waiting on `word`.
pub fn wake(word: &AtomicU32, count: u32) {
    unsafe { syscall(sys::WAKE, word as *const _ as u64, count as u64, 0) };
}

/// 0 free, 1 held, 2 held and someone is waiting. No system call unless two
/// threads actually collide.
pub struct RawMutex(AtomicU32);
impl RawMutex {
    pub const fn new() -> Self {
        RawMutex(AtomicU32::new(0))
    }
    #[inline]
    pub fn lock(&self) {
        if self.0.compare_exchange(0, 1, SeqCst, SeqCst).is_ok() {
            return;
        }
        while self.0.swap(2, SeqCst) != 0 {
            wait(&self.0, 2, 0);
        }
    }
    #[inline]
    pub fn unlock(&self) {
        if self.0.swap(0, SeqCst) == 2 {
            wake(&self.0, 1);
        }
    }
}
impl Default for RawMutex {
    fn default() -> Self {
        Self::new()
    }
}

pub struct Mutex<T> {
    raw: RawMutex,
    value: UnsafeCell<T>,
}
unsafe impl<T: Send> Sync for Mutex<T> {}
unsafe impl<T: Send> Send for Mutex<T> {}
pub struct MutexGuard<'a, T>(&'a Mutex<T>);
impl<T> Mutex<T> {
    pub const fn new(value: T) -> Self {
        Mutex { raw: RawMutex::new(), value: UnsafeCell::new(value) }
    }
    pub fn lock(&self) -> MutexGuard<'_, T> {
        self.raw.lock();
        MutexGuard(self)
    }
}
impl<T> Deref for MutexGuard<'_, T> {
    type Target = T;
    fn deref(&self) -> &T {
        unsafe { &*self.0.value.get() }
    }
}
impl<T> DerefMut for MutexGuard<'_, T> {
    fn deref_mut(&mut self) -> &mut T {
        unsafe { &mut *self.0.value.get() }
    }
}
impl<T> Drop for MutexGuard<'_, T> {
    fn drop(&mut self) {
        self.0.raw.unlock();
    }
}
