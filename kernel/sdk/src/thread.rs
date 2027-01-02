//! Threads. Each one stays on the core it starts on.
use crate::sync::{wait, wake};
use crate::{abi::sys, syscall};
use alloc::boxed::Box;
use alloc::sync::Arc;
use core::sync::atomic::{AtomicU32, Ordering::SeqCst};

pub struct JoinHandle(Arc<AtomicU32>);
impl JoinHandle {
    pub fn join(self) {
        while self.0.load(SeqCst) == 0 {
            wait(&self.0, 0, 0);
        }
    }
}

type Job = Box<dyn FnOnce() + Send>;

extern "C" fn start(arg: u64) -> ! {
    let job = unsafe { Box::from_raw(arg as *mut Job) };
    job();
    unsafe { syscall(sys::THREAD_EXIT, 0, 0, 0) };
    loop {}
}

/// Start a thread on the `core`-th game core, or let the kernel spread threads
/// over the game cores. Returns None when the program has too many threads.
pub fn spawn_on<F: FnOnce() + Send + 'static>(core: Option<usize>, f: F) -> Option<JoinHandle> {
    let done = Arc::new(AtomicU32::new(0));
    let flag = done.clone();
    let job: Job = Box::new(move || {
        f();
        flag.store(1, SeqCst);
        wake(&flag, u32::MAX);
    });
    let arg = Box::into_raw(Box::new(job));
    let r = unsafe {
        syscall(sys::THREAD_SPAWN, start as *const () as u64, arg as u64, core.map_or(u64::MAX, |c| c as u64))
    };
    if r < 0 {
        drop(unsafe { Box::from_raw(arg) });
        return None;
    }
    Some(JoinHandle(done))
}
pub fn spawn<F: FnOnce() + Send + 'static>(f: F) -> JoinHandle {
    spawn_on(None, f).expect("too many threads")
}
/// The core this thread runs on.
pub fn core_id() -> usize {
    unsafe { syscall(sys::CORE_ID, 0, 0, 0) as usize }
}
