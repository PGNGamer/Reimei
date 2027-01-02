//! Threads and scheduling.
//!
//! The design is built around what a game needs:
//!
//! * Core 0 is the system core. It takes device interrupts and puts frames on
//!   the screen. Every other core belongs to the game.
//! * A thread stays on the core it was given. Its cache stays warm and the
//!   kernel needs no locks between cores on the switch path.
//! * There is no regular timer tick. A core that runs one thread is never
//!   interrupted by the kernel; the timer is set only when a thread is waiting
//!   for the core or a sleep is due, to the exact clock cycle.
use crate::arch::{self, V_RESCHED};
use crate::cpu::{rdtsc, TSC_HZ};
use crate::sync::{irq_restore, irq_save, SpinLock};
use crate::user::Process;
use crate::{apic, paging};
use alloc::boxed::Box;
use alloc::collections::VecDeque;
use alloc::vec::Vec;
use core::alloc::Layout;
use core::arch::asm;
use core::ptr::{null, null_mut};
use core::sync::atomic::{AtomicBool, AtomicI64, AtomicPtr, AtomicU32, AtomicU64, Ordering::SeqCst};

pub const MAX_CPUS: usize = 64;
pub const KSTACK: usize = 32 * 1024;
pub const READY: u64 = 0;
pub const BLOCKED: u64 = 1;
pub const DEAD: u64 = 2;

pub struct Thread {
    sp: u64,
    kstack: u64,
    kstack_top: u64,
    pub cr3: u64,
    pub cpu: u32,
    pub proc: *const Process,
    /// (block count << 2) | READY, BLOCKED or DEAD. The count makes a wake-up
    /// meant for an earlier sleep miss.
    pub state: AtomicU64,
    /// True while a core is still using this thread's kernel stack.
    pub on_cpu: AtomicBool,
    pub result: AtomicI64,
    idle: bool,
    /// For a game thread: where it starts, its stack, its argument.
    pub start: (u64, u64, u64),
    /// The game's own GS base. In the kernel it sits in the "swapped" register.
    pub gs: u64,
}

#[repr(C)]
pub struct PerCpu {
    // The first three fields are used by the entry code in arch.rs.
    pub kernel_rsp: u64,
    pub user_rsp: u64,
    pub this: *mut PerCpu,
    pub id: u32,
    pub apic_id: u32,
    pub current: *mut Thread,
    pub idle: *mut Thread,
    prev: *mut Thread,
    slice_end: u64,
    pub armed: u64,
    pub cr3: AtomicU64,
    gs: u64,
    /// Set by another core that changed this game's page tables.
    pub flush: AtomicBool,
    rq: SpinLock<VecDeque<*mut Thread>>,
    sleepers: SpinLock<Vec<(u64, u64, *mut Thread)>>,
    pub tss: arch::Tss,
    pub gdt: [u64; 7],
    pub online: AtomicBool,
}

static CPUS: [AtomicPtr<PerCpu>; MAX_CPUS] = [const { AtomicPtr::new(null_mut()) }; MAX_CPUS];
pub static NCPU: AtomicU32 = AtomicU32::new(1);
pub static PANICKED: AtomicBool = AtomicBool::new(false);

#[inline]
pub unsafe fn percpu() -> *mut PerCpu {
    let p: *mut PerCpu;
    asm!("mov {}, gs:[16]", out(reg) p, options(nostack, preserves_flags, readonly));
    p
}
#[inline]
pub unsafe fn current() -> *mut Thread {
    (*percpu()).current
}
pub fn cpu(id: u32) -> *mut PerCpu {
    CPUS[id as usize].load(SeqCst)
}
pub fn ncpu() -> u32 {
    NCPU.load(SeqCst)
}
/// The n-th core a game may use.
pub fn game_cpu(n: u64) -> u32 {
    let c = ncpu() as u64;
    if c == 1 {
        0
    } else {
        (1 + n % (c - 1)) as u32
    }
}

pub unsafe fn new_cpu(id: u32, stack_top: u64) -> *mut PerCpu {
    let idle = Box::into_raw(Box::new(Thread {
        sp: 0,
        kstack: 0,
        kstack_top: stack_top,
        cr3: paging::kernel_root(),
        cpu: id,
        proc: null(),
        state: AtomicU64::new(READY),
        on_cpu: AtomicBool::new(true),
        result: AtomicI64::new(0),
        idle: true,
        start: (0, 0, 0),
        gs: 0,
    }));
    let df = alloc::alloc::alloc(Layout::from_size_align_unchecked(4096, 16)) as u64;
    let mut tss: arch::Tss = core::mem::zeroed();
    tss.rsp0 = stack_top;
    tss.ist[0] = df + 4096;
    tss.iomap = 104;
    let c = Box::into_raw(Box::new(PerCpu {
        kernel_rsp: stack_top,
        user_rsp: 0,
        this: null_mut(),
        id,
        apic_id: 0,
        current: idle,
        idle,
        prev: idle,
        slice_end: 0,
        armed: u64::MAX,
        cr3: AtomicU64::new(paging::kernel_root()),
        gs: 0,
        flush: AtomicBool::new(false),
        rq: SpinLock::new(VecDeque::with_capacity(128)),
        sleepers: SpinLock::new(Vec::with_capacity(128)),
        tss,
        gdt: [0; 7],
        online: AtomicBool::new(false),
    }));
    (*c).this = c;
    CPUS[id as usize].store(c, SeqCst);
    c
}

/// A thread with a kernel stack, not yet runnable.
pub unsafe fn new_thread(cr3: u64, proc: *const Process) -> *mut Thread {
    let kstack = alloc::alloc::alloc(Layout::from_size_align_unchecked(KSTACK, 16)) as u64;
    if kstack == 0 {
        return null_mut();
    }
    Box::into_raw(Box::new(Thread {
        sp: 0,
        kstack,
        kstack_top: kstack + KSTACK as u64,
        cr3,
        cpu: 0,
        proc,
        state: AtomicU64::new(DEAD),
        on_cpu: AtomicBool::new(false),
        result: AtomicI64::new(0),
        idle: false,
        start: (0, 0, 0),
        gs: 0,
    }))
}
pub unsafe fn free_thread(t: *mut Thread) {
    alloc::alloc::dealloc((*t).kstack as *mut u8, Layout::from_size_align_unchecked(KSTACK, 16));
    drop(Box::from_raw(t));
}

/// Make a dead (or new) thread start at `entry(arg)` the next time it runs.
pub unsafe fn init_thread(t: *mut Thread, entry: extern "sysv64" fn(u64) -> !, arg: u64) {
    let f = ((*t).kstack_top as *mut u64).sub(8);
    // Matches what switch_context pops: float control words, r15, r14, r13,
    // r12, rbx, rbp, return address.
    let frame = [0x037F_0000_1F80, 0, 0, arg, entry as usize as u64, 0, 0, arch::thread_start as *const () as usize as u64];
    for (i, v) in frame.iter().enumerate() {
        f.add(i).write(*v);
    }
    (*t).sp = f as u64;
    let seq = ((*t).state.load(SeqCst) >> 2) + 1;
    (*t).state.store(seq << 2 | READY, SeqCst);
}

pub unsafe fn enqueue(t: *mut Thread) {
    let irq = irq_save();
    let target = cpu((*t).cpu);
    (*target).rq.lock().push_back(t);
    kick(target);
    irq_restore(irq);
}

pub unsafe fn spawn_kernel(on: u32, entry: extern "sysv64" fn(u64) -> !) -> *mut Thread {
    let t = new_thread(paging::kernel_root(), null());
    assert!(!t.is_null());
    (*t).cpu = on;
    init_thread(t, entry, 0);
    enqueue(t);
    t
}

/// Tell a core that its run queue changed.
unsafe fn kick(target: *mut PerCpu) {
    if target == percpu() {
        arm_timer();
    } else {
        apic::ipi((*target).apic_id, V_RESCHED);
    }
}

fn slice() -> u64 {
    TSC_HZ.load(SeqCst) / 1000
}

/// Set this core's timer for the next thing that needs it, or switch it off.
/// Interrupts must be off.
pub unsafe fn arm_timer() {
    let c = percpu();
    let mut next = u64::MAX;
    for s in (*c).sleepers.lock().iter() {
        next = next.min(s.0);
    }
    if !(*(*c).current).idle && !(*c).rq.lock().is_empty() {
        next = next.min((*c).slice_end);
    }
    if next != (*c).armed {
        (*c).armed = next;
        apic::set_deadline(next);
    }
}

/// Switch to the next thread waiting for this core. Interrupts must be off and
/// no lock held. With `requeue`, the current thread stays runnable.
pub unsafe fn schedule(requeue: bool) {
    let c = percpu();
    let prev = (*c).current;
    let next = {
        let mut q = (*c).rq.lock();
        if requeue && !(*prev).idle {
            q.push_back(prev);
        }
        let n = q.pop_front().unwrap_or((*c).idle);
        // Inside the lock, so that tearing a game down never sees a thread that
        // has left the queue but is not yet marked as running.
        (*n).on_cpu.store(true, SeqCst);
        n
    };
    (*c).slice_end = rdtsc() + slice();
    if next == prev {
        arm_timer();
        return;
    }
    (*c).current = next;
    (*c).prev = prev;
    (*c).kernel_rsp = (*next).kstack_top;
    (*c).tss.rsp0 = (*next).kstack_top;
    if (*next).gs != (*c).gs {
        (*c).gs = (*next).gs;
        crate::cpu::wrmsr(0xC000_0102, (*next).gs);
    }
    if (*next).cr3 != (*c).cr3.load(SeqCst) {
        (*c).cr3.store((*next).cr3, SeqCst);
        asm!("mov cr3, {}", in(reg) (*next).cr3, options(nostack, preserves_flags));
    }
    arch::switch_context(&raw mut (*prev).sp, (*next).sp);
    finish_switch();
}

/// Runs on the new thread's stack, right after a switch.
pub extern "sysv64" fn finish_switch() {
    unsafe {
        let c = percpu();
        (*(*c).prev).on_cpu.store(false, SeqCst);
        arm_timer();
    }
}

/// Mark the current thread as about to sleep. Returns the ticket a wake-up needs.
pub unsafe fn prepare_block() -> u64 {
    let t = current();
    let seq = ((*t).state.load(SeqCst) >> 2) + 1;
    (*t).state.store(seq << 2 | BLOCKED, SeqCst);
    seq
}
/// Undo `prepare_block` because there turned out to be work to do.
pub unsafe fn cancel_block(seq: u64) {
    let t = current();
    let c = percpu();
    let undone = {
        let _q = (*c).rq.lock();
        (*t).state.compare_exchange(seq << 2 | BLOCKED, seq << 2 | READY, SeqCst, SeqCst).is_ok()
    };
    if !undone {
        // Someone already woke this thread and queued it; take that turn.
        schedule(false);
    }
}

/// Wake a thread that went to sleep with ticket `seq`. False if it was not
/// sleeping on that ticket any more.
pub unsafe fn wake_thread(t: *mut Thread, seq: u64, result: i64) -> bool {
    let irq = irq_save();
    let target = cpu((*t).cpu);
    let woke = {
        let mut q = (*target).rq.lock();
        let dying = !(*t).proc.is_null() && (*(*t).proc).dying.load(SeqCst);
        if !dying
            && (*t).state.compare_exchange(seq << 2 | BLOCKED, seq << 2 | READY, SeqCst, SeqCst).is_ok()
        {
            (*t).result.store(result, SeqCst);
            q.push_back(t);
            true
        } else {
            false
        }
    };
    if woke {
        kick(target);
    }
    irq_restore(irq);
    woke
}
/// Wake a kernel service thread if it is asleep.
pub unsafe fn wake_kernel(t: *mut Thread) {
    let s = (*t).state.load(SeqCst);
    if s & 3 == BLOCKED {
        wake_thread(t, s >> 2, 0);
    }
}

pub unsafe fn exit_current() -> ! {
    let t = current();
    let seq = ((*t).state.load(SeqCst) >> 2) + 1;
    (*t).state.store(seq << 2 | DEAD, SeqCst);
    schedule(false);
    unreachable!()
}

pub unsafe fn sleep_until(deadline: u64) {
    let c = percpu();
    let t = current();
    while rdtsc() < deadline {
        if !(*t).proc.is_null() && (*(*t).proc).dying.load(SeqCst) {
            return;
        }
        let seq = prepare_block();
        (*c).sleepers.lock().push((deadline, seq, t));
        schedule(false);
    }
}

/// Sleep from a kernel service thread (which runs with interrupts on).
pub unsafe fn ksleep_us(us: u64) {
    asm!("cli");
    sleep_until(rdtsc() + TSC_HZ.load(SeqCst) / 1_000_000 * us);
    asm!("sti");
}

/// Called at the end of every interrupt.
pub unsafe fn tick(from_user: bool) {
    if PANICKED.load(SeqCst) {
        loop {
            asm!("cli", "hlt");
        }
    }
    let c = percpu();
    flush_if_asked(c);
    let now = rdtsc();
    let mut due = [(0u64, null_mut::<Thread>()); 16];
    let mut n = 0;
    {
        let mut s = (*c).sleepers.lock();
        let mut i = 0;
        while i < s.len() && n < due.len() {
            if s[i].0 <= now {
                let e = s.swap_remove(i);
                due[n] = (e.1, e.2);
                n += 1;
            } else {
                i += 1;
            }
        }
    }
    for d in &due[..n] {
        wake_thread(d.1, d.0, reimei_abi::ERR_TIMEOUT);
    }
    let cur = (*c).current;
    if from_user && !(*cur).proc.is_null() && (*(*cur).proc).dying.load(SeqCst) {
        exit_current();
    }
    let waiting = !(*c).rq.lock().is_empty();
    if waiting && ((*cur).idle || now >= (*c).slice_end) {
        schedule(true);
    } else {
        arm_timer();
    }
}

pub unsafe fn set_gs(base: u64) {
    (*current()).gs = base;
    (*percpu()).gs = base;
    crate::cpu::wrmsr(0xC000_0102, base);
}

unsafe fn flush_if_asked(c: *mut PerCpu) {
    if (*c).flush.load(SeqCst) {
        asm!("mov {t}, cr3", "mov cr3, {t}", t = out(reg) _, options(nostack, preserves_flags));
        (*c).flush.store(false, SeqCst);
    }
}
static FLUSHING: AtomicBool = AtomicBool::new(false);
/// Make every core that runs the game with these page tables forget its
/// address translations. Returns when all have. The caller holds no lock: a
/// core that is waiting for one cannot answer. A core inside a system call
/// answers only when that is done, so memory freed after this is not in use.
pub unsafe fn flush_game(root: u64) {
    let me = percpu();
    while FLUSHING.swap(true, SeqCst) {
        flush_if_asked(me); // someone else may be waiting for this core
        core::hint::spin_loop();
    }
    asm!("mov {t}, cr3", "mov cr3, {t}", t = out(reg) _, options(nostack, preserves_flags));
    for id in 0..ncpu() {
        let c = cpu(id);
        if c != me && (*c).cr3.load(SeqCst) == root {
            (*c).flush.store(true, SeqCst);
            apic::ipi((*c).apic_id, V_RESCHED);
        }
    }
    for id in 0..ncpu() {
        let c = cpu(id);
        while c != me && (*c).flush.load(SeqCst) {
            core::hint::spin_loop();
        }
    }
    FLUSHING.store(false, SeqCst);
}

pub unsafe fn idle() -> ! {
    loop {
        asm!("cli");
        if !(*percpu()).rq.lock().is_empty() {
            schedule(false);
        }
        asm!("sti", "hlt");
    }
}

/// Remove every trace of a game's threads from the queues. `all` also clears
/// sleep and wait lists, which is only safe once none of them is running.
pub unsafe fn purge(p: *const Process, all: bool) {
    for id in 0..ncpu() {
        let c = cpu(id);
        (*c).rq.lock().retain(|t| (**t).proc != p);
        if all {
            (*c).sleepers.lock().retain(|e| (*e.2).proc != p);
        }
    }
    if all {
        FUTEX.lock().retain(|e| (*e.2).proc != p);
    }
}
pub unsafe fn kick_others() {
    let me = percpu();
    for id in 0..ncpu() {
        if cpu(id) != me {
            apic::ipi((*cpu(id)).apic_id, V_RESCHED);
        }
    }
}

// Waiting on a word of memory ("futex"): the building block for locks, joins
// and waiting for a frame or for input. Keyed by physical address, so a wait on
// the shared page meets wake-ups sent by the kernel.
static FUTEX: SpinLock<Vec<(u64, u64, *mut Thread)>> = SpinLock::new(Vec::new());

pub unsafe fn futex_wait(pa: u64, expected: u32, deadline: u64) -> i64 {
    let t = current();
    let seq;
    {
        let mut f = FUTEX.lock();
        if (pa as *const u32).read_volatile() != expected {
            return reimei_abi::ERR_AGAIN;
        }
        seq = prepare_block();
        f.push((pa, seq, t));
    }
    if deadline != 0 {
        (*percpu()).sleepers.lock().push((deadline, seq, t));
    }
    schedule(false);
    let r = (*t).result.load(SeqCst);
    if r == reimei_abi::ERR_TIMEOUT {
        FUTEX.lock().retain(|e| !(e.2 == t && e.1 == seq));
    }
    r
}
pub unsafe fn futex_wake(pa: u64, max: u64) -> u64 {
    let mut f = FUTEX.lock();
    let mut woken = 0;
    let mut i = 0;
    while i < f.len() && woken < max {
        if f[i].0 == pa {
            let e = f.swap_remove(i);
            if wake_thread(e.2, e.1, 0) {
                woken += 1;
            }
        } else {
            i += 1;
        }
    }
    woken
}
