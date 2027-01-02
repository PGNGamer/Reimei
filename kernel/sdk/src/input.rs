//! Keyboard and mouse. State and events are read straight from the shared page.
use crate::abi::{InputEvent, EVENTS};
use crate::{shared, sync};
use core::sync::atomic::Ordering::SeqCst;

/// Is this key held down right now? Key codes are in `abi::key`.
#[inline]
pub fn key(code: u8) -> bool {
    shared().keys[code as usize >> 5].load(SeqCst) & 1 << (code & 31) != 0
}

/// Reads input events in order, each with the clock time it happened.
pub struct Events {
    next: u32,
}
impl Events {
    /// Starts with whatever happens from now on.
    pub fn new() -> Self {
        Events { next: shared().input_seq.load(SeqCst) }
    }
    pub fn poll(&mut self) -> Option<InputEvent> {
        let s = shared();
        let seq = s.input_seq.load(SeqCst);
        if self.next == seq {
            return None;
        }
        if seq.wrapping_sub(self.next) > EVENTS as u32 {
            self.next = seq.wrapping_sub(EVENTS as u32);
        }
        let e = unsafe { (&raw const s.events[self.next as usize % EVENTS]).read_volatile() };
        self.next = self.next.wrapping_add(1);
        Some(e)
    }
    /// Sleep until there is input, or until `deadline` (0 = no limit).
    pub fn wait(&self, deadline: u64) {
        sync::wait(&shared().input_seq, self.next, deadline);
    }
}
impl Default for Events {
    fn default() -> Self {
        Self::new()
    }
}
