//! Windows' structured exceptions: raising, finding a handler, unwinding.
//!
//! Every 64-bit Windows function has a table entry that says how to undo its
//! stack frame and which handler, if any, wants to see exceptions.
use crate::thread::{own, stack_range};
use crate::util::*;
use crate::{api, pe, stop};
use alloc::format;
use alloc::vec::Vec;
use core::arch::naked_asm;
use core::sync::atomic::{AtomicUsize, Ordering::SeqCst};
use reimei_sdk::abi::{sys, FaultFrame, IMAGE_VA};
use reimei_sdk::{log, sync::Mutex, syscall};

/// A Windows CONTEXT: all registers of a thread.
#[repr(C, align(16))]
#[derive(Clone, Copy)]
pub struct Context(pub [u64; 154]);
// Positions in it, in 8-byte steps.
pub const RAX: usize = 15;
pub const RSP: usize = 19;
pub const RIP: usize = 31;
const XMM: usize = 52;

impl Context {
    pub const fn new() -> Self {
        Context([0; 154])
    }
    fn reg(&mut self, n: usize) -> &mut u64 {
        &mut self.0[RAX + n] // Windows keeps them in the processor's own order
    }
}

const UNWINDING: u32 = 2;
const EXIT_UNWIND: u32 = 4;
pub const TARGET: u32 = 0x20;
pub const ANY_UNWIND: u32 = 0x66;

#[repr(C)]
#[derive(Clone, Copy)]
pub struct Record {
    pub code: u32,
    pub flags: u32,
    pub next: usize,
    pub address: u64,
    pub count: u32,
    pub pad: u32,
    pub info: [usize; 15],
}
impl Record {
    pub const fn new(code: u32) -> Self {
        Record { code, flags: 0, next: 0, address: 0, count: 0, pad: 0, info: [0; 15] }
    }
}
/// What a language handler is told about the frame it looks at.
#[repr(C)]
pub struct Dispatcher {
    pub pc: u64,
    pub base: usize,
    pub entry: usize,
    pub frame: u64,
    pub target: u64,
    pub ctx: *mut Context,
    pub handler: usize,
    pub data: usize,
    pub history: usize,
    pub scope: u32,
    pub pad: u32,
}
type Handler = unsafe extern "win64" fn(*mut Record, u64, *mut Context, *mut Dispatcher) -> i32;

/// An exception on its way to a handler. Linked per thread, on the stack. An
/// unwind that reaches this runtime's own frames goes on from `ctx`.
pub struct Dispatch {
    pub ctx: *const Context,
    pub outer: usize,
}

static VECTORED: Mutex<Vec<usize>> = Mutex::new(Vec::new());
static LAST_RESORT: AtomicUsize = AtomicUsize::new(0);

fn in_runtime(pc: u64) -> bool {
    (IMAGE_VA..IMAGE_VA + (64 << 20)).contains(&pc)
}

/// Undo one frame: `c` becomes the state in the caller. Returns the handler
/// for `want` (1 = exceptions, 2 = unwinding) with its data, and the frame.
pub unsafe fn unwind_frame(want: u8, base: usize, pc: u64, entry: usize, c: &mut Context) -> (Option<(usize, usize)>, u64) {
    let mut entry = entry;
    let mut offset = pc as usize - base - get::<u32>(entry, 0) as usize;
    let mut frame = c.0[RSP];
    let mut handler = None;
    let mut first = true;
    let mut popped = false;
    for _ in 0..32 {
        let mut u = base + (get::<u32>(entry, 8) as usize & !1);
        if get::<u32>(entry, 8) & 1 != 0 {
            entry = u; // points at another entry
            u = base + get::<u32>(entry, 8) as usize;
        }
        let (head, prolog, count, fp): (u8, u8, u8, u8) = (get(u, 0), get(u, 1), get(u, 2), get(u, 3));
        let (flags, count) = (head >> 3, count as usize);
        let code = |i: usize| get::<u16>(u, 4 + i * 2);
        let in_prolog = first && offset < prolog as usize;
        if first && fp & 15 != 0 {
            // The frame register is set once the prolog has got that far.
            let set = !in_prolog || (0..count).any(|i| code(i) >> 8 & 15 == 3 && (code(i) & 0xFF) as usize <= offset);
            if set {
                frame = (*c.reg((fp & 15) as usize)).wrapping_sub((fp >> 4) as u64 * 16);
            }
        }
        let mut i = 0;
        while i < count {
            let w = code(i);
            let (op, info) = (w >> 8 & 15, (w >> 12) as usize);
            let size = match op {
                1 => 2 + info,
                4 | 8 | 6 => 2,
                5 | 9 | 7 => 3,
                _ => 1,
            };
            if first && (w & 0xFF) as usize > offset {
                i += size; // not executed yet
                continue;
            }
            let long = || code(i + 1) as u64 | (code(i + 2) as u64) << 16;
            match op {
                0 => {
                    let sp = c.0[RSP] as usize;
                    *c.reg(info) = get(sp, 0);
                    c.0[RSP] = sp as u64 + 8;
                }
                1 => c.0[RSP] += if info == 0 { code(i + 1) as u64 * 8 } else { long() },
                2 => c.0[RSP] += info as u64 * 8 + 8,
                3 => c.0[RSP] = (*c.reg((fp & 15) as usize)).wrapping_sub((fp >> 4) as u64 * 16),
                4 => *c.reg(info) = get(frame as usize, code(i + 1) as usize * 8),
                5 => *c.reg(info) = get(frame as usize, long() as usize),
                8 | 9 => {
                    let off = if op == 8 { code(i + 1) as usize * 16 } else { long() as usize };
                    c.0[XMM + info * 2] = get(frame as usize, off);
                    c.0[XMM + info * 2 + 1] = get(frame as usize, off + 8);
                }
                10 => {
                    let sp = c.0[RSP] as usize + info * 8;
                    c.0[RIP] = get(sp, 0);
                    c.0[RSP] = get(sp, 24);
                    popped = true;
                }
                _ => {}
            }
            i += size;
        }
        let after = u + 4 + count.next_multiple_of(2) * 2;
        if flags & 4 != 0 {
            entry = after; // the rest of the frame is described there
            offset = usize::MAX;
            first = false;
            continue;
        }
        if flags & want != 0 && !in_prolog {
            handler = Some((base + get::<u32>(after, 0) as usize, after + 4));
        }
        break;
    }
    if !popped {
        let sp = c.0[RSP] as usize;
        c.0[RIP] = get(sp, 0);
        c.0[RSP] = sp as u64 + 8;
    }
    (handler, frame)
}

fn on_stack(sp: u64) -> bool {
    let (lo, hi) = stack_range();
    (lo as u64..hi as u64 - 8).contains(&sp) && sp % 8 == 0
}
/// If the walk has come to this runtime's own code, go on from the exception
/// that was being delivered there. False at the end of the program's stack.
unsafe fn pass_runtime(c: &mut Context) -> bool {
    if !on_stack(c.0[RSP]) {
        return false;
    }
    if !in_runtime(c.0[RIP]) {
        return c.0[RIP] != 0;
    }
    let mut d = own().dispatch;
    while d != 0 {
        let x = &*(d as *const Dispatch);
        if d as u64 >= c.0[RSP] - 8 {
            *c = *x.ctx;
            return on_stack(c.0[RSP]);
        }
        d = x.outer;
    }
    false
}

/// Load every register from `c` and go on there.
#[unsafe(naked)]
unsafe extern "win64" fn jump_to(c: *const Context) -> ! {
    naked_asm!(
        "mov eax, ss", "push rax", "push qword ptr [rcx + 0x98]", "push 0x202", "mov eax, cs", "push rax", "push qword ptr [rcx + 0xF8]",
        "ldmxcsr [rcx + 0x34]",
        "movaps xmm0, [rcx + 0x1A0]", "movaps xmm1, [rcx + 0x1B0]", "movaps xmm2, [rcx + 0x1C0]", "movaps xmm3, [rcx + 0x1D0]",
        "movaps xmm4, [rcx + 0x1E0]", "movaps xmm5, [rcx + 0x1F0]", "movaps xmm6, [rcx + 0x200]", "movaps xmm7, [rcx + 0x210]",
        "movaps xmm8, [rcx + 0x220]", "movaps xmm9, [rcx + 0x230]", "movaps xmm10, [rcx + 0x240]", "movaps xmm11, [rcx + 0x250]",
        "movaps xmm12, [rcx + 0x260]", "movaps xmm13, [rcx + 0x270]", "movaps xmm14, [rcx + 0x280]", "movaps xmm15, [rcx + 0x290]",
        "mov rax, [rcx + 0x78]", "mov rdx, [rcx + 0x88]", "mov rbx, [rcx + 0x90]", "mov rbp, [rcx + 0xA0]", "mov rsi, [rcx + 0xA8]",
        "mov rdi, [rcx + 0xB0]", "mov r8, [rcx + 0xB8]", "mov r9, [rcx + 0xC0]", "mov r10, [rcx + 0xC8]", "mov r11, [rcx + 0xD0]",
        "mov r12, [rcx + 0xD8]", "mov r13, [rcx + 0xE0]", "mov r14, [rcx + 0xE8]", "mov r15, [rcx + 0xF0]", "mov rcx, [rcx + 0x80]",
        "iretq"
    )
}
pub unsafe fn resume(c: &Context) -> ! {
    let o = own();
    while o.dispatch != 0 && (o.dispatch as u64) < c.0[RSP] {
        o.dispatch = (*(o.dispatch as *const Dispatch)).outer;
    }
    jump_to(c)
}

/// Look for a handler. Returns only if the exception was dealt with and the
/// program goes on where it was (`c` may have been changed).
pub unsafe fn dispatch(r: &mut Record, c: &mut Context) {
    let me = Dispatch { ctx: c, outer: own().dispatch };
    let pointers = [r as *mut Record as usize, c as *mut Context as usize];
    own().dispatch = &me as *const _ as usize;
    let list = VECTORED.lock().clone();
    for f in list {
        let f: extern "win64" fn(*const usize) -> i32 = core::mem::transmute(f);
        if f(pointers.as_ptr()) == -1 {
            own().dispatch = me.outer;
            return;
        }
    }
    let mut w = *c;
    while pass_runtime(&mut w) {
        let pc = w.0[RIP];
        let Some((base, entry)) = pe::function_entry(pc as usize) else {
            // No entry: a function without a frame. Its caller is on top.
            w.0[RIP] = get(w.0[RSP] as usize, 0);
            w.0[RSP] += 8;
            continue;
        };
        let (h, frame) = unwind_frame(1, base, pc, entry, &mut w);
        let Some((h, data)) = h else { continue };
        let mut d = Dispatcher { pc, base, entry, frame, target: 0, ctx: &mut w, handler: h, data, history: 0, scope: 0, pad: 0 };
        let f: Handler = core::mem::transmute(h);
        if f(r, frame, c, &mut d) == 0 {
            own().dispatch = me.outer;
            return;
        }
    }
    let f = LAST_RESORT.load(SeqCst);
    if f != 0 {
        let f: extern "win64" fn(*const usize) -> i32 = core::mem::transmute(f);
        match f(pointers.as_ptr()) {
            -1 => {
                own().dispatch = me.outer;
                return;
            }
            1 => crate::kernel32::exit_process(r.code),
            _ => {}
        }
    }
    crash(r, c)
}

unsafe fn crash(r: &Record, c: &Context) -> ! {
    let pc = c.0[RIP] as usize;
    let place = match pe::by_addr(pc) {
        Some(m) => format!("{} + {:#x}", m.name, pc - m.base),
        None if in_runtime(pc as u64) => format!("Reimei's Windows part + {:#x}", pc - IMAGE_VA as usize),
        None => format!("{pc:#x}"),
    };
    let what = match r.code {
        0xC000_0005 => format!("It used memory it does not own ({:#x}).", r.info[1]),
        0xC000_0094 => "It divided by zero.".into(),
        0xC000_001D => "It used an instruction this processor does not have.".into(),
        0x8000_0003 => "It stopped itself (breakpoint).".into(),
        0xE06D_7363 | 0x2047_4343 => "It raised a C++ error that it did not handle.".into(),
        c => format!("Error {c:#010x}."),
    };
    for i in 0..4 {
        log!("windows: registers {:x?}", &c.0[RAX + i * 4..RAX + i * 4 + 4]);
    }
    stop("The program crashed", &format!("{what}\n\nPlace: {place}\n\nThe program was stopped. Nothing else is affected."), 128)
}

/// Undo frames from `start` up to `frame`, running their clean-up handlers,
/// then go on at `ip` there. With `last` set, call that first; it returns
/// where to go on.
pub unsafe fn unwind(start: &Context, frame: u64, ip: u64, r: *mut Record, value: u64, last: Option<&mut dyn FnMut(&mut Context) -> u64>) -> ! {
    let mut local = Record::new(0xC000_0027);
    let r = if r.is_null() { &mut local } else { &mut *r };
    r.flags |= UNWINDING | if frame == 0 { EXIT_UNWIND } else { 0 };
    let mut c = *start;
    loop {
        if !pass_runtime(&mut c) {
            crash(r, start);
        }
        let pc = c.0[RIP];
        let mut up = c;
        let Some((base, entry)) = pe::function_entry(pc as usize) else {
            c.0[RIP] = get(c.0[RSP] as usize, 0);
            c.0[RSP] += 8;
            continue;
        };
        let (h, at) = unwind_frame(2, base, pc, entry, &mut up);
        if at == frame {
            r.flags |= TARGET;
        }
        if let Some((h, data)) = h {
            let mut d = Dispatcher { pc, base, entry, frame: at, target: ip, ctx: &mut c, handler: h, data, history: 0, scope: 0, pad: 0 };
            let f: Handler = core::mem::transmute(h);
            f(r, at, &mut c, &mut d);
        }
        if at == frame {
            break;
        }
        c = up;
    }
    c.0[RAX] = value;
    c.0[RIP] = ip;
    if let Some(f) = last {
        c.0[RIP] = f(&mut c);
    }
    resume(&c)
}

#[unsafe(naked)]
pub unsafe extern "win64" fn RtlCaptureContext(c: *mut Context) {
    naked_asm!(
        "mov [rcx + 0x78], rax", "mov [rcx + 0x80], rcx", "mov [rcx + 0x88], rdx", "mov [rcx + 0x90], rbx", "lea rax, [rsp + 8]",
        "mov [rcx + 0x98], rax", "mov [rcx + 0xA0], rbp", "mov [rcx + 0xA8], rsi", "mov [rcx + 0xB0], rdi", "mov [rcx + 0xB8], r8",
        "mov [rcx + 0xC0], r9", "mov [rcx + 0xC8], r10", "mov [rcx + 0xD0], r11", "mov [rcx + 0xD8], r12", "mov [rcx + 0xE0], r13",
        "mov [rcx + 0xE8], r14", "mov [rcx + 0xF0], r15", "mov rax, [rsp]", "mov [rcx + 0xF8], rax",
        "mov dword ptr [rcx + 0x30], 0x10000F", "stmxcsr [rcx + 0x34]", "mov eax, cs", "mov [rcx + 0x38], ax", "mov eax, ss",
        "mov [rcx + 0x42], ax", "mov dword ptr [rcx + 0x44], 0x202",
        "movups [rcx + 0x1A0], xmm0", "movups [rcx + 0x1B0], xmm1", "movups [rcx + 0x1C0], xmm2", "movups [rcx + 0x1D0], xmm3",
        "movups [rcx + 0x1E0], xmm4", "movups [rcx + 0x1F0], xmm5", "movups [rcx + 0x200], xmm6", "movups [rcx + 0x210], xmm7",
        "movups [rcx + 0x220], xmm8", "movups [rcx + 0x230], xmm9", "movups [rcx + 0x240], xmm10", "movups [rcx + 0x250], xmm11",
        "movups [rcx + 0x260], xmm12", "movups [rcx + 0x270], xmm13", "movups [rcx + 0x280], xmm14", "movups [rcx + 0x290], xmm15",
        "mov rax, [rcx + 0x78]", "ret"
    )
}
/// Functions that need to know the registers of whoever called them: they get
/// that state and a pointer to their arguments.
macro_rules! with_context {
    ($($name:ident => $f:path),*) => {
        $(#[unsafe(naked)]
        pub unsafe extern "win64" fn $name() {
            naked_asm!(
                "mov [rsp + 8], rcx", "mov [rsp + 16], rdx", "mov [rsp + 24], r8", "mov [rsp + 32], r9",
                "sub rsp, 0x4F8", "lea rcx, [rsp + 0x20]", "call {cap}",
                "mov rax, [rsp + 0x4F8]", "mov [rsp + 0x20 + 0xF8], rax", "lea rax, [rsp + 0x500]", "mov [rsp + 0x20 + 0x98], rax",
                "lea rcx, [rsp + 0x20]", "lea rdx, [rsp + 0x500]", "call {f}", "add rsp, 0x4F8", "ret",
                cap = sym RtlCaptureContext, f = sym $f)
        })*
        pub static RAW: &[crate::Export] = &[
            $(crate::Export(stringify!($name), $name as *const ()),)*
            crate::Export("RtlCaptureContext", RtlCaptureContext as *const ()),
        ];
    };
}
with_context!(RaiseException => raise, RtlRaiseException => raise_record, RtlUnwindEx => unwind_ex, RtlUnwind => unwind_plain,
    _CxxThrowException => crate::cxx::throw);

unsafe extern "win64" fn raise(c: &mut Context, a: *const u64) {
    let mut r = Record::new(*a as u32);
    r.flags = *a.add(1) as u32 & 1;
    r.address = c.0[RIP];
    r.count = (*a.add(2) as u32).min(15);
    let p = *a.add(3) as usize;
    for i in 0..if p == 0 { 0 } else { r.count as usize } {
        r.info[i] = get(p, i * 8);
    }
    if r.code == 0x406D_1388 {
        return; // "my name is ...", for a debugger
    }
    dispatch(&mut r, c);
    resume(c)
}
unsafe extern "win64" fn raise_record(c: &mut Context, a: *const u64) {
    dispatch(&mut *(*a as *mut Record), c);
    resume(c)
}
unsafe extern "win64" fn unwind_ex(c: &mut Context, a: *const u64) {
    let r = *a.add(2) as *mut Record;
    let consolidate = !r.is_null() && (*r).code == 0x8000_0029;
    let mut call = |_: &mut Context| {
        let f: extern "win64" fn(*mut Record) -> u64 = core::mem::transmute((*r).info[0]);
        f(r)
    };
    unwind(c, *a, *a.add(1), r, *a.add(3), if consolidate { Some(&mut call) } else { None })
}
unsafe extern "win64" fn unwind_plain(c: &mut Context, a: *const u64) {
    unwind(c, *a, *a.add(1), *a.add(2) as *mut Record, *a.add(3), None)
}

/// The kernel sends a thread here when the processor refused something.
#[unsafe(naked)]
unsafe extern "sysv64" fn fault_entry() -> ! {
    naked_asm!(
        "mov rbx, rdi", "sub rsp, 0x508", "and rsp, -16", "lea rcx, [rsp + 0x20]", "call {cap}",
        "lea rdi, [rsp + 0x20]", "mov rsi, rbx", "call {f}", "ud2",
        cap = sym RtlCaptureContext, f = sym faulted)
}
unsafe extern "sysv64" fn faulted(c: &mut Context, f: &FaultFrame) -> ! {
    let g = &f.regs; // r15 r14 r13 r12 r11 r10 r9 r8 rdi rsi rbp rbx rdx rcx rax
    for (n, from) in [(0, 14), (1, 13), (2, 12), (3, 11), (5, 10), (6, 9), (7, 8), (8, 7), (9, 6), (10, 5), (11, 4), (12, 3), (13, 2), (14, 1), (15, 0)] {
        *c.reg(n) = g[from];
    }
    c.0[RSP] = f.rsp;
    c.0[RIP] = f.rip;
    let mut r = Record::new(match f.vector {
        0 => 0xC000_0094,
        1 => 0x8000_0004,
        3 => 0x8000_0003,
        6 => 0xC000_001D,
        13 if f.err != 0 => 0xC000_0409, // `int 0x29`: the program gives up
        16 | 19 => 0xC000_0090,
        _ => 0xC000_0005,
    });
    r.address = f.rip;
    if f.vector == 3 {
        r.address -= 1;
        c.0[RIP] -= 1;
    }
    if r.code == 0xC000_0005 {
        r.count = 2;
        r.info[0] = if f.err & 16 != 0 { 8 } else { (f.err >> 1 & 1) as usize };
        r.info[1] = if f.vector == 14 { f.address as usize } else { usize::MAX };
    }
    dispatch(&mut r, c);
    resume(c)
}
pub unsafe fn install() {
    syscall(sys::FAULT_HANDLER, fault_entry as *const () as u64, 0, 0);
}

api! {
    RtlRestoreContext(c: *const Context, r: *const Record) {
        let mut c = *c;
        if !r.is_null() && (*r).code == 0x8000_0029 {
            let f: extern "win64" fn(*const Record) -> u64 = core::mem::transmute((*r).info[0]);
            c.0[RIP] = f(r);
        }
        resume(&c)
    }
    RtlLookupFunctionEntry(pc: usize, base: *mut usize, _history: usize) -> usize {
        match pe::function_entry(pc) {
            Some((b, e)) => { *base = b; e }
            None => { if let Some(m) = pe::by_addr(pc) { *base = m.base; } 0 }
        }
    }
    RtlVirtualUnwind(kind: u32, base: usize, pc: u64, entry: usize, c: *mut Context, data: *mut usize, frame: *mut u64, _nv: usize) -> usize {
        let (h, f) = unwind_frame(kind as u8, base, pc, entry, &mut *c);
        *frame = f;
        match h {
            Some((h, d)) => { *data = d; h }
            None => 0,
        }
    }
    RtlPcToFileHeader(pc: usize, base: *mut usize) -> usize {
        let b = pe::by_addr(pc).map_or(0, |m| m.base);
        *base = b;
        b
    }
    AddVectoredExceptionHandler(first: u32, f: usize) -> usize {
        let mut v = VECTORED.lock();
        if first != 0 { v.insert(0, f) } else { v.push(f) }
        f
    }
    RemoveVectoredExceptionHandler(f: usize) -> u32 {
        let mut v = VECTORED.lock();
        let n = v.len();
        v.retain(|&x| x != f);
        (v.len() < n) as u32
    }
    SetUnhandledExceptionFilter(f: usize) -> usize { LAST_RESORT.swap(f, SeqCst) }
    UnhandledExceptionFilter(p: *const usize) -> i32 {
        crash(&*(*p as *const Record), &*(*p.add(1) as *const Context))
    }
    _XcptFilter(_code: u32, _p: usize) -> i32 { 0 }
    _seh_filter_exe(_code: u32, _p: usize) -> i32 { 0 }
    _seh_filter_dll(_code: u32, _p: usize) -> i32 { 0 }

    // C's `__try`: a table of guarded ranges in each function.
    __C_specific_handler(r: *mut Record, frame: u64, c: *mut Context, d: *mut Dispatcher) -> i32 {
        let d = &mut *d;
        let pc = (d.pc - d.base as u64) as u32;
        let n: u32 = get(d.data, 0);
        let mut i = d.scope;
        while i < n {
            let s = d.data + 4 + i as usize * 16;
            let (begin, end, filter, target): (u32, u32, u32, u32) = (get(s, 0), get(s, 4), get(s, 8), get(s, 12));
            i += 1;
            if pc < begin || pc >= end {
                continue;
            }
            if (*r).flags & ANY_UNWIND != 0 {
                if target == 0 {
                    d.scope = i;
                    let f: extern "win64" fn(u8, u64) = core::mem::transmute(d.base + filter as usize);
                    f(1, frame);
                } else if (*r).flags & TARGET != 0 && d.base as u64 + target as u64 == d.target {
                    return 1;
                }
            } else if target != 0 {
                let verdict = if filter == 1 { 1 } else {
                    let p = [r as usize, c as usize];
                    let f: extern "win64" fn(*const usize, u64) -> i32 = core::mem::transmute(d.base + filter as usize);
                    f(p.as_ptr(), frame)
                };
                if verdict < 0 {
                    return 0;
                }
                if verdict > 0 {
                    let start = *(*(own().dispatch as *const Dispatch)).ctx;
                    unwind(&start, frame, d.base as u64 + target as u64, r, (*r).code as u64, None)
                }
            }
        }
        1
    }
}
