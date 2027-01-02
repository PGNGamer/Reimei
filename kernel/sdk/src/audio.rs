//! Sound. Samples go straight into the ring the sound card is playing, a
//! chosen moment ahead of the play position. No system calls.
use crate::abi::AUDIO_VA;
use crate::{shared, time};
use core::sync::atomic::Ordering::SeqCst;

/// One moment of sound: left and right, each -32768..32767.
pub type Frame = [i16; 2];

/// Frames per second, or 0 if this PC has no sound.
pub fn rate() -> u64 {
    shared().audio_rate as u64
}
/// How many frames have been played since start-up, right now.
pub fn position() -> u64 {
    let s = shared();
    loop {
        let t = s.audio_tsc.load(SeqCst);
        let played = s.audio_played.load(SeqCst);
        if t == s.audio_tsc.load(SeqCst) {
            // The card reports now and then; the clock fills in between.
            let since = (time::now().saturating_sub(t) as u128 * rate() as u128 / time::hz() as u128) as u64;
            return played + since.min(rate() / 20);
        }
    }
}

pub struct Out {
    next: u64,
    /// How far ahead of the play position to start after a gap, in frames.
    pub lead: u64,
}
impl Out {
    pub fn new() -> Out {
        Out { next: 0, lead: 480 }
    }
    /// Frames written but not yet played.
    pub fn queued(&self) -> u64 {
        self.next.saturating_sub(position())
    }
    /// Play these frames right after what is already queued. Frames that would
    /// not fit in the ring are left out; returns how many were taken.
    pub fn write(&mut self, frames: &[Frame]) -> usize {
        if rate() == 0 {
            return 0;
        }
        let size = shared().audio_frames as u64;
        let pos = position();
        if self.next < pos + self.lead / 2 {
            self.next = pos + self.lead;
        }
        let room = (pos + size - 512).saturating_sub(self.next) as usize;
        let n = frames.len().min(room);
        for f in &frames[..n] {
            unsafe { (AUDIO_VA as *mut Frame).add((self.next % size) as usize).write_volatile(*f) };
            self.next += 1;
        }
        n
    }
}
impl Default for Out {
    fn default() -> Self {
        Self::new()
    }
}
