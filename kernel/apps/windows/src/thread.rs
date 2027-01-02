//! Threads, and the block of data Windows code expects behind the GS register.
use crate::util::{get, put};
use crate::{heap, obj, pe, vm};
use alloc::boxed::Box;
use alloc::sync::Arc;
use alloc::vec::Vec;
use core::arch::{asm, naked_asm};
use core::sync::atomic::{AtomicU32, AtomicUsize, Ordering::SeqCst};
use reimei_sdk::abi::sys;
use reimei_sdk::{sync, sync::Mutex, syscall};

pub struct ThreadInfo {
    pub id: u32,
    pub done: AtomicU32,
    pub code: AtomicU32,
    /// Above 0 while the thread may not start.
    pub suspended: AtomicU32,
    start: usize,
    param: usize,
    stack: usize,
    stack_size: usize,
}

// Offsets in the thread block. Up to 0x1800 they are Windows' own.
const STACK_BASE: usize = 0x08;
const STACK_LIMIT: usize = 0x10;
const SELF: usize = 0x30;
pub const TLS_POINTERS: usize = 0x58;
const PEB: usize = 0x60;
pub const LAST_ERROR: usize = 0x68;
pub const TLS_SLOTS: usize = 0x1480;
pub const TLS_COUNT: usize = 64;
pub const FLS: usize = 0x2000;
pub const FLS_COUNT: usize = 128;
pub const OWN: usize = 0x2400;
const TEB_SIZE: usize = 0x3000;

/// What this runtime keeps for each thread.
#[repr(C)]
pub struct Own {
    pub info: *const ThreadInfo,
    /// Stack the kernel gave the thread, used to start and end it.
    kernel_sp: usize,
    /// Exceptions being delivered, innermost first (see seh.rs).
    pub dispatch: usize,
    pub errno: i32,
    pub rand: u32,
    pub strtok: usize,
    /// C++ exceptions being handled, innermost first (see cxx.rs).
    pub caught: usize,
    pub tm: [i32; 9],
    pub text: [u8; 64],
}

pub static PEB_AT: AtomicUsize = AtomicUsize::new(0);
static NEXT_ID: AtomicU32 = AtomicU32::new(100);
pub static LIVE: AtomicU32 = AtomicU32::new(1);
pub static FLS_CALLBACKS: Mutex<Vec<Option<usize>>> = Mutex::new(Vec::new());

#[inline]
pub fn teb() -> usize {
    let t: usize;
    unsafe { asm!("mov {}, gs:[0x30]", out(reg) t, options(nostack, preserves_flags, readonly)) };
    t
}
#[inline]
#[allow(clippy::mut_from_ref)]
pub fn own() -> &'static mut Own {
    unsafe { &mut *((teb() + OWN) as *mut Own) }
}
pub fn id() -> u32 {
    unsafe { get(teb(), 0x48) }
}
pub fn current() -> Arc<ThreadInfo> {
    unsafe {
        let p = own().info;
        Arc::increment_strong_count(p);
        Arc::from_raw(p)
    }
}
pub fn set_error(e: u32) {
    unsafe { put(teb(), LAST_ERROR, e) };
}
pub fn last_error() -> u32 {
    unsafe { get(teb(), LAST_ERROR) }
}
pub fn stack_range() -> (usize, usize) {
    unsafe { (get(teb(), STACK_LIMIT), get(teb(), STACK_BASE)) }
}

unsafe fn make_teb(info: &Arc<ThreadInfo>) -> usize {
    let t = heap::zalloc(TEB_SIZE);
    if t == 0 {
        return 0;
    }
    put(t, 0, usize::MAX);
    put(t, STACK_BASE, info.stack + info.stack_size);
    put(t, STACK_LIMIT, info.stack);
    put(t, SELF, t);
    put(t, 0x40, 4usize * 25);
    put(t, 0x48, info.id as usize);
    put(t, TLS_POINTERS, heap::zalloc(pe::MAX_TLS * 8));
    put(t, PEB, PEB_AT.load(SeqCst));
    let own = &mut *((t + OWN) as *mut Own);
    own.info = Arc::into_raw(info.clone());
    own.rand = 1;
    t
}

/// Call `f(arg)` on another stack, and come back.
#[unsafe(naked)]
unsafe extern "sysv64" fn on_stack(top: usize, f: usize, arg: usize) {
    naked_asm!("push rbp", "mov rbp, rsp", "mov rsp, rdi", "mov rdi, rdx", "call rsi", "mov rsp, rbp", "pop rbp", "ret")
}
#[unsafe(naked)]
unsafe extern "sysv64" fn switch_to(sp: usize, f: usize) -> ! {
    naked_asm!("mov rsp, rdi", "and rsp, -16", "call rsi", "ud2")
}
fn here() -> usize {
    let s: usize;
    unsafe { asm!("mov {}, rsp", out(reg) s, options(nomem, nostack, preserves_flags)) };
    s
}

fn new_info(start: usize, param: usize, stack: usize, suspended: bool) -> Option<Arc<ThreadInfo>> {
    let size = stack.clamp(1 << 20, 64 << 20).next_multiple_of(0x1_0000);
    let base = vm::alloc(size);
    if base == 0 {
        return None;
    }
    Some(Arc::new(ThreadInfo {
        id: NEXT_ID.fetch_add(4, SeqCst),
        done: AtomicU32::new(0),
        code: AtomicU32::new(259),
        suspended: AtomicU32::new(suspended as u32),
        start,
        param,
        stack: base,
        stack_size: size,
    }))
}

/// Become the program's first thread.
pub unsafe fn run_main(f: extern "sysv64" fn(usize)) -> ! {
    let Some(info) = new_info(0, 0, 8 << 20, false) else { crate::stop("Not enough memory", "", 1) };
    PEB_AT.store(heap::zalloc(0x1000), SeqCst);
    let t = make_teb(&info);
    syscall(sys::SET_GS, t as u64, 0, 0);
    own().kernel_sp = here() - 4096;
    crate::seh::install();
    on_stack(info.stack + info.stack_size - 64, f as *const () as usize, 0);
    reimei_sdk::exit(0)
}

extern "C" fn first(arg: u64) -> ! {
    unsafe {
        let t = arg as usize;
        syscall(sys::SET_GS, t as u64, 0, 0);
        own().kernel_sp = here() - 1024;
        let info = current();
        loop {
            let n = info.suspended.load(SeqCst);
            if n == 0 {
                break;
            }
            sync::wait(&info.suspended, n, 0);
        }
        on_stack(info.stack + info.stack_size - 64, body as *const () as usize, 0);
        loop {}
    }
}
unsafe extern "sysv64" fn body(_: usize) {
    pe::attach_thread(true);
    let (start, param) = ((*own().info).start, (*own().info).param);
    let f: extern "win64" fn(usize) -> u32 = core::mem::transmute(start);
    exit_thread(f(param))
}
pub unsafe fn create(start: usize, param: usize, stack: usize, suspended: bool) -> Option<(usize, u32)> {
    let info = new_info(start, param, stack, suspended)?;
    let t = make_teb(&info);
    if t == 0 {
        vm::free(info.stack);
        return None;
    }
    let tid = info.id;
    let h = obj::add(obj::Obj::Thread(info.clone()));
    LIVE.fetch_add(1, SeqCst);
    if syscall(sys::THREAD_SPAWN, first as *const () as u64, t as u64, u64::MAX) < 0 {
        LIVE.fetch_sub(1, SeqCst);
        obj::close(h);
        vm::free(info.stack);
        return None;
    }
    Some((h, tid))
}
/// End this thread from anywhere in it.
pub unsafe fn exit_thread(code: u32) -> ! {
    (*own().info).code.store(code, SeqCst);
    let calls: Vec<(usize, usize)> = FLS_CALLBACKS
        .lock()
        .iter()
        .enumerate()
        .filter_map(|(i, c)| Some((c.filter(|&c| c != 0)?, get(teb(), FLS + i * 8))))
        .filter(|c| c.1 != 0)
        .collect();
    for (f, v) in calls {
        let f: extern "win64" fn(usize) = core::mem::transmute(f);
        f(v);
    }
    pe::attach_thread(false);
    if LIVE.fetch_sub(1, SeqCst) == 1 {
        crate::kernel32::exit_process(code)
    }
    switch_to(own().kernel_sp, last as *const () as usize)
}
/// Runs on the kernel's stack, so the Windows one can go.
unsafe extern "sysv64" fn last() -> ! {
    let info = Arc::from_raw(own().info);
    let tls: usize = get(teb(), TLS_POINTERS);
    for i in 0..pe::MAX_TLS {
        heap::free(get(tls, i * 8));
    }
    heap::free(tls);
    let t = teb();
    if info.stack_size > 0 {
        vm::free(info.stack);
    }
    info.done.store(1, SeqCst);
    obj::notify();
    drop(info);
    syscall(sys::SET_GS, 0, 0, 0);
    heap::free(t);
    syscall(sys::THREAD_EXIT, 0, 0, 0);
    loop {}
}
pub fn leak<T>(v: T) -> &'static mut T {
    Box::leak(Box::new(v))
}
