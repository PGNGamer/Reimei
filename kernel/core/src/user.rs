//! Games: loading them, their system calls, and ending them.
//!
//! One program runs at a time, as on a console: the home screen or a game. It
//! runs in user mode in its own address space and can reach nothing but its own
//! memory, the display buffers and a read-only status page.
use crate::arch::{Frame, UCODE, UDATA};
use crate::display::{self, shared, shared_ptr};
use crate::mem::{self, BLOCK, PAGE};
use crate::paging::{self, user_to_phys, LENT, NX, U, W};
use crate::sched::{self, Thread, DEAD};
use crate::sync::{Global, SpinLock};
use crate::uefi::BootFile;
use crate::{cpu, log};
use alloc::boxed::Box;
use alloc::vec::Vec;
use core::arch::asm;
use core::ptr::null_mut;
use core::sync::atomic::{AtomicBool, AtomicI64, AtomicPtr, Ordering::SeqCst};
use reimei_abi::*;

pub struct Process {
    pub root: u64,
    /// Set once the program is to end. Its threads stop at their next
    /// interrupt or system call.
    pub dying: AtomicBool,
    threads: Vec<*mut Thread>,
    heap_blocks: u64,
    next_core: u64,
    app: usize,
}
pub struct Apps {
    pub files: [Option<BootFile>; 24],
    pub count: usize,
    pub home: usize,
    pub autorun: Option<usize>,
}
pub static APPS: Global<Apps> = Global::new();
/// The running program, or 0. Also guards changes to its thread list and heap.
static PROC: SpinLock<usize> = SpinLock::new(0);
const NONE: i64 = -1;
static REQUEST: AtomicI64 = AtomicI64::new(NONE);
static EXIT_CODE: AtomicI64 = AtomicI64::new(0);
pub static SUPERVISOR: AtomicPtr<Thread> = AtomicPtr::new(null_mut());

fn app_name(i: usize) -> &'static str {
    let s = &shared().apps[i].name;
    let len = s.iter().position(|&c| c == 0).unwrap_or(s.len());
    core::str::from_utf8(&s[..len]).unwrap_or("?")
}

/// Ask for the running program to be replaced by program `app`.
unsafe fn request(app: i64, code: i64) {
    let p = PROC.lock();
    if *p == 0 {
        return;
    }
    if REQUEST.compare_exchange(NONE, app, SeqCst, SeqCst).is_ok() {
        EXIT_CODE.store(code, SeqCst);
        (*(*p as *const Process)).dying.store(true, SeqCst);
        drop(p);
        sched::wake_kernel(SUPERVISOR.load(SeqCst));
    }
}
/// F12: leave the game, whatever it is doing.
pub unsafe fn go_home() {
    let home = APPS.get().home;
    if shared().app as usize != home {
        request(home as i64, 0);
    }
}
pub unsafe fn boot_request() {
    let a = APPS.get();
    REQUEST.store(a.autorun.unwrap_or(a.home) as i64, SeqCst);
}

unsafe fn user_copy(root: u64, mut va: u64, len: usize, mut f: impl FnMut(*mut u8, usize, usize)) -> bool {
    let mut done = 0;
    while done < len {
        let Some(pa) = user_to_phys(root, va) else { return false };
        let n = ((PAGE - va % PAGE) as usize).min(len - done);
        f(pa as *mut u8, done, n);
        done += n;
        va += n as u64;
    }
    true
}
unsafe fn user_read(root: u64, va: u64, out: &mut [u8]) -> bool {
    let dst = out.as_mut_ptr();
    user_copy(root, va, out.len(), |p, at, n| core::ptr::copy_nonoverlapping(p, dst.add(at), n))
}
unsafe fn user_write(root: u64, va: u64, src: &[u8]) -> bool {
    user_copy(root, va, src.len(), |p, at, n| core::ptr::copy_nonoverlapping(src.as_ptr().add(at), p, n))
}

fn rd<const N: usize>(d: &[u8], at: usize) -> Option<[u8; N]> {
    d.get(at..at.checked_add(N)?)?.try_into().ok()
}
fn r16(d: &[u8], at: usize) -> Option<usize> {
    Some(u16::from_le_bytes(rd(d, at)?) as usize)
}
fn r32(d: &[u8], at: usize) -> Option<usize> {
    Some(u32::from_le_bytes(rd(d, at)?) as usize)
}

fn r64(d: &[u8], at: usize) -> Option<u64> {
    Some(u64::from_le_bytes(rd(d, at)?))
}

/// Load a program file (a static, position-independent 64-bit ELF) into an
/// address space. Returns where it starts.
unsafe fn load_image(root: u64, d: &[u8]) -> Option<u64> {
    const MAX: u64 = 512 << 20;
    if rd(d, 0)? != *b"\x7FELF" || d.get(4)? != &2 || r16(d, 18)? != 0x3E {
        return None;
    }
    let entry = r64(d, 24)?;
    let (phoff, phsize, phnum) = (r64(d, 32)? as usize, r16(d, 54)?, r16(d, 56)?);
    let mut dynamic = None;
    for i in 0..phnum {
        let ph = phoff.checked_add(i * phsize)?;
        let (kind, flags) = (r32(d, ph)?, r32(d, ph + 4)?);
        let (off, va, filesz, memsz) = (r64(d, ph + 8)? as usize, r64(d, ph + 16)?, r64(d, ph + 32)? as usize, r64(d, ph + 40)?);
        if kind == 2 {
            dynamic = Some((off, filesz));
        }
        if kind != 1 {
            continue;
        }
        if va.checked_add(memsz)? > MAX || filesz as u64 > memsz {
            return None;
        }
        let perm = if flags & 1 != 0 {
            U
        } else if flags & 2 != 0 {
            U | W | NX
        } else {
            U | NX
        };
        let mut page = va & !(PAGE - 1);
        while page < va + memsz {
            if user_to_phys(root, IMAGE_VA + page).is_none() {
                let frame = mem::alloc_page()?;
                if paging::map_page(root, IMAGE_VA + page, frame, perm).is_none() {
                    mem::free_page(frame);
                    return None;
                }
            }
            page += PAGE;
        }
        if !user_write(root, IMAGE_VA + va, d.get(off..off.checked_add(filesz)?)?) {
            return None;
        }
    }
    // The program may be loaded anywhere; fix the absolute addresses in it.
    if let Some((off, size)) = dynamic {
        let (mut rela, mut relasz) = (0, 0);
        for i in 0..size / 16 {
            match r64(d, off + i * 16)? {
                7 => rela = r64(d, off + i * 16 + 8)?,
                8 => relasz = r64(d, off + i * 16 + 8)?,
                _ => {}
            }
        }
        if relasz > MAX {
            return None;
        }
        for i in 0..relasz / 24 {
            let mut e = [0u8; 24];
            if !user_read(root, IMAGE_VA + rela + i * 24, &mut e) {
                return None;
            }
            let (at, info, addend) = (r64(&e, 0)?, r64(&e, 8)?, r64(&e, 16)?);
            if info as u32 != 8 || !user_write(root, IMAGE_VA + at, &IMAGE_VA.wrapping_add(addend).to_le_bytes()) {
                return None;
            }
        }
    }
    if user_to_phys(root, IMAGE_VA.checked_add(entry)?).is_none() {
        return None;
    }
    Some(IMAGE_VA + entry)
}

/// Where a new game thread begins: drop to user mode.
extern "sysv64" fn user_entry(t: u64) -> ! {
    unsafe {
        let (rip, rsp, arg) = (*(t as *mut Thread)).start;
        asm!(
            "push {ss}", "push {rsp}", "push 0x202", "push {cs}", "push {rip}",
            "xor eax, eax", "xor ebx, ebx", "xor ecx, ecx", "xor edx, edx", "xor esi, esi", "xor ebp, ebp",
            "xor r8d, r8d", "xor r9d, r9d", "xor r10d, r10d", "xor r11d, r11d",
            "xor r12d, r12d", "xor r13d, r13d", "xor r14d, r14d", "xor r15d, r15d",
            "swapgs", "iretq",
            ss = const UDATA, cs = const UCODE, rsp = in(reg) rsp, rip = in(reg) rip,
            in("rdi") arg, options(noreturn)
        );
    }
}

/// Start a thread in the program. The caller holds PROC.
unsafe fn spawn(p: &mut Process, rip: u64, arg: u64, hint: i64) -> i64 {
    if !(USER_BASE..USER_END).contains(&rip) {
        return ERR_INVALID;
    }
    // Reuse a finished thread's slot, stack and kernel stack if there is one.
    let free = p.threads.iter().position(|&t| (*t).state.load(SeqCst) & 3 == DEAD && !(*t).on_cpu.load(SeqCst));
    let i = match free {
        Some(i) => i,
        None => {
            if p.threads.len() >= MAX_THREADS {
                return ERR_AGAIN;
            }
            let t = sched::new_thread(p.root, p);
            if t.is_null() {
                return ERR_NO_MEMORY;
            }
            p.threads.push(t);
            p.threads.len() - 1
        }
    };
    let top = STACKS_VA + (i as u64 + 1) * STACK_SLOT;
    let mut va = top - STACK_SIZE;
    while va < top {
        if user_to_phys(p.root, va).is_none() {
            let Some(frame) = mem::alloc_page() else { return ERR_NO_MEMORY };
            if paging::map_page(p.root, va, frame, U | W | NX).is_none() {
                mem::free_page(frame);
                return ERR_NO_MEMORY;
            }
        }
        va += PAGE;
    }
    let t = p.threads[i];
    (*t).cpu = sched::game_cpu(if hint >= 0 {
        hint as u64
    } else {
        p.next_core += 1;
        p.next_core - 1
    });
    (*t).start = (rip, top - 8, arg);
    sched::init_thread(t, user_entry, t as u64);
    sched::enqueue(t);
    i as i64
}

unsafe fn mem_grow(p: &mut Process, blocks: u64) -> i64 {
    if blocks == 0 || blocks > 512 {
        return ERR_INVALID;
    }
    let start = HEAP_VA + p.heap_blocks * BLOCK;
    for _ in 0..blocks {
        // Keep some memory back for the kernel itself.
        if mem::FRAMES.lock().free < 48 << 20 {
            return ERR_NO_MEMORY;
        }
        let Some(b) = mem::alloc_block() else { return ERR_NO_MEMORY };
        if paging::map_block(p.root, HEAP_VA + p.heap_blocks * BLOCK, b, U | W | NX).is_none() {
            mem::free_block(b);
            return ERR_NO_MEMORY;
        }
        p.heap_blocks += 1;
    }
    shared().mem_free.store(mem::FRAMES.lock().free, SeqCst);
    start as i64
}

unsafe fn sys_log(p: &Process, ptr: u64, len: u64) -> i64 {
    let mut buf = [0u8; 400];
    let n = (len as usize).min(buf.len());
    if !user_read(p.root, ptr, &mut buf[..n]) {
        return ERR_INVALID;
    }
    for b in &mut buf[..n] {
        if !(0x20..0x7F).contains(b) {
            *b = b'?';
        }
    }
    log!("[{}] {}", app_name(p.app), core::str::from_utf8_unchecked(&buf[..n]));
    OK
}

pub extern "sysv64" fn syscall(a0: u64, a1: u64, a2: u64, _a3: u64, nr: u64) -> i64 {
    unsafe {
        let p = (*sched::current()).proc as *mut Process;
        if (*p).dying.load(SeqCst) {
            sched::exit_current();
        }
        let r = match nr {
            sys::NOP => OK,
            sys::EXIT => {
                request(APPS.get().home as i64, a0 as i64);
                sched::exit_current()
            }
            sys::LOG => sys_log(&*p, a0, a1),
            sys::THREAD_SPAWN => {
                let _g = PROC.lock();
                if (*p).dying.load(SeqCst) {
                    ERR_DENIED
                } else {
                    spawn(&mut *p, a0, a1, a2 as i64)
                }
            }
            sys::THREAD_EXIT => sched::exit_current(),
            sys::WAIT => match user_to_phys((*p).root, a0) {
                Some(pa) if a0 % 4 == 0 => sched::futex_wait(pa, a1 as u32, a2),
                _ => ERR_INVALID,
            },
            sys::WAKE => match user_to_phys((*p).root, a0) {
                Some(pa) => sched::futex_wake(pa, a1) as i64,
                None => ERR_INVALID,
            },
            sys::SLEEP_UNTIL => {
                let limit = cpu::rdtsc() + cpu::TSC_HZ.load(SeqCst) * 3600;
                sched::sleep_until(a0.min(limit));
                OK
            }
            sys::PRESENT => display::present(a0),
            sys::FULL_RES => display::full_res(a0),
            sys::MEM_GROW => {
                let _g = PROC.lock();
                mem_grow(&mut *p, a0)
            }
            sys::LAUNCH if (a0 as usize) < APPS.get().count => {
                request(a0 as i64, 0);
                sched::exit_current()
            }
            sys::CORE_ID => (*sched::percpu()).id as i64,
            _ => ERR_INVALID,
        };
        if (*p).dying.load(SeqCst) {
            sched::exit_current();
        }
        r
    }
}

/// A game did something the processor refused. End the game, not the system.
pub unsafe fn fault(f: &Frame) -> ! {
    let addr: u64;
    asm!("mov {}, cr2", out(reg) addr);
    let what = match f.vector {
        0 => "divided by zero",
        6 => "ran an invalid instruction",
        13 => "tried a privileged operation",
        14 => "touched memory it does not own",
        _ => "hit a processor fault",
    };
    let p = (*sched::current()).proc;
    log!(
        "REIMEI-FAULT app={} vector={} address={:#x} at={:#x}: it {}",
        app_name((*p).app), f.vector, if f.vector == 14 { addr } else { 0 }, f.rip, what
    );
    request(APPS.get().home as i64, 128 + f.vector as i64);
    sched::exit_current()
}

unsafe fn start(app: usize) -> bool {
    let Some(file) = APPS.get().files[app] else { return false };
    let Some(root) = paging::new_user_root() else { return false };
    let d = display::DISPLAY.get();
    let loaded = (|| {
        let entry = load_image(root, file.data)?;
        for i in 0..SHARED_PAGES as u64 {
            paging::map_page(root, SHARED_VA + i * PAGE, shared_ptr() as u64 + i * PAGE, U | NX | LENT)?;
        }
        for i in 0..d.plan.stride * BUFFERS as u64 / BLOCK {
            paging::map_block(root, DISPLAY_VA + i * BLOCK, d.buffers + i * BLOCK, U | W | NX | LENT)?;
        }
        for (i, page) in crate::sound::pages().iter().enumerate() {
            paging::map_page(root, AUDIO_VA + i as u64 * PAGE, *page, U | W | NX | LENT)?;
        }
        Some(entry)
    })();
    let Some(entry) = loaded else {
        paging::free_user_root(root);
        return false;
    };
    display::reset();
    crate::sound::silence();
    (*shared_ptr()).app = app as u32;
    let p = Box::into_raw(Box::new(Process {
        root,
        dying: AtomicBool::new(false),
        threads: Vec::with_capacity(MAX_THREADS),
        heap_blocks: 0,
        next_core: 1,
        app,
    }));
    let mut g = PROC.lock();
    if spawn(&mut *p, entry, 0, 0) < 0 {
        drop(g);
        end(p);
        return false;
    }
    *g = p as usize;
    true
}

/// Stop every thread of a program and free everything it had.
unsafe fn end(p: *mut Process) {
    (*p).dying.store(true, SeqCst);
    sched::purge(p, false);
    sched::kick_others();
    while (*p).threads.iter().any(|&t| (*t).on_cpu.load(SeqCst)) {
        core::hint::spin_loop();
    }
    sched::purge(p, true);
    for &t in &(*p).threads {
        sched::free_thread(t);
    }
    paging::free_user_root((*p).root);
    drop(Box::from_raw(p));
    shared().mem_free.store(mem::FRAMES.lock().free, SeqCst);
}

/// Kernel thread that swaps one program for the next.
pub extern "sysv64" fn supervisor(_: u64) -> ! {
    unsafe {
        loop {
            asm!("cli");
            let seq = sched::prepare_block();
            let req = REQUEST.load(SeqCst);
            if req == NONE {
                sched::schedule(false);
                continue;
            }
            sched::cancel_block(seq);
            asm!("sti");
            let old = core::mem::replace(&mut *PROC.lock(), 0) as *mut Process;
            if !old.is_null() {
                let app = (*old).app;
                end(old);
                let code = EXIT_CODE.load(SeqCst);
                log!("{} ended with code {}", app_name(app), code);
                if APPS.get().autorun == Some(app) {
                    // The automated test: report, and close the emulator if we are in one.
                    log!("REIMEI-EXIT code={}", code);
                    cpu::outl(0xF4, code as u32);
                }
            }
            REQUEST.store(NONE, SeqCst);
            let home = APPS.get().home;
            if !start(req as usize) {
                log!("could not start {}", app_name(req as usize));
                if req as usize == home || !start(home) {
                    panic!("the home screen could not be started");
                }
            }
            log!("started {}", app_name(shared().app as usize));
        }
    }
}
