//! C++ exceptions as Microsoft's compiler makes them (table format 3).
//!
//! Each function has a list of states, what to destroy when leaving each one,
//! and its `try` blocks with the types their `catch` parts accept.
use crate::seh::{self, Context, Dispatch, Dispatcher, Record, ANY_UNWIND, RIP, TARGET};
use crate::thread::own;
use crate::util::*;
use crate::{api, heap};

const CXX: u32 = 0xE06D_7363;
const MAGIC: usize = 0x1993_0520;

/// An exception whose `catch` is running.
struct Caught {
    record: Record,
    outer: usize,
    rethrown: bool,
}

pub unsafe extern "win64" fn throw(c: &mut Context, a: *const u64) {
    let (mut object, mut info) = (*a as usize, *a.add(1) as usize);
    if info == 0 {
        // `throw;` passes on the exception being handled.
        let cur = own().caught;
        if cur == 0 {
            crate::stop("The program crashed", "It passed on a C++ error when there was none.", 128);
        }
        let cur = &mut *(cur as *mut Caught);
        cur.rethrown = true;
        (object, info) = (cur.record.info[1], cur.record.info[2]);
    }
    let mut r = Record::new(CXX);
    r.flags = 1;
    r.address = c.0[RIP];
    r.count = 4;
    r.info[..4].copy_from_slice(&[MAGIC, object, info, crate::pe::by_addr(info).map_or(0, |m| m.base)]);
    seh::dispatch(&mut r, c);
    seh::resume(c)
}

struct Func {
    base: usize,
    at: usize,
}
impl Func {
    unsafe fn u(&self, off: usize) -> usize {
        get::<u32>(self.at, off) as usize
    }
    /// State of the function at a code address.
    unsafe fn state_at(&self, pc: u64) -> i32 {
        let (n, map) = (self.u(20), self.base + self.u(24));
        let rva = (pc - self.base as u64) as u32;
        let mut s = -1;
        for i in 0..n {
            if rva < get::<u32>(map, i * 8) {
                break;
            }
            s = get(map, i * 8 + 4);
        }
        s
    }
    unsafe fn leaves_to(&self, state: i32) -> i32 {
        get(self.base + self.u(8), state as usize * 8)
    }
    /// Destroy what was alive in `from`, down to `to`.
    unsafe fn clean(&self, mut from: i32, to: i32, frame: u64) {
        while from > to && from >= 0 && from < self.u(4) as i32 {
            let action: u32 = get(self.base + self.u(8), from as usize * 8 + 4);
            from = self.leaves_to(from);
            if action != 0 {
                // These pieces of code take the frame in the second register.
                let f: extern "win64" fn(u64, u64) = core::mem::transmute(self.base + action as usize);
                f(0, frame);
            }
        }
    }
    unsafe fn blocks(&self) -> (usize, usize) {
        (self.u(12), self.base + self.u(16))
    }
    /// If the running code is a `catch` part: the frame of the function it
    /// belongs to, and the state outside its `try`.
    unsafe fn catch_part(&self, begin: u32, frame: u64) -> Option<(u64, i32)> {
        let (n, t) = self.blocks();
        for i in 0..n {
            let b = t + i * 20;
            let (count, list): (u32, u32) = (get(b, 12), get(b, 16));
            for j in 0..count as usize {
                let h = self.base + list as usize + j * 20;
                if get::<u32>(h, 12) == begin {
                    let real = get(frame as usize, get::<u32>(h, 16) as usize);
                    return Some((real, self.leaves_to(get(b, 0))));
                }
            }
        }
        None
    }
}

/// Does `catch` handler `h` take this exception? Gives the matching type.
unsafe fn accepts(f: &Func, h: usize, r: &Record) -> Option<usize> {
    let kind: u32 = get(h, 4);
    let any = kind == 0 || get::<u8>(f.base + kind as usize, 16) == 0;
    if r.code != CXX {
        return None; // `catch (...)` takes C++ errors only, as Windows programs expect
    }
    let (info, base) = (r.info[2], r.info[3]);
    let list = base + get::<u32>(info, 12) as usize;
    let n: u32 = get(list, 0);
    for i in 0..n as usize {
        let t = base + get::<u32>(list, 4 + i * 4) as usize;
        if any {
            return Some(0);
        }
        let name = base + get::<u32>(t, 4) as usize + 16;
        if aslice(name as *const u8, -1) == aslice((f.base + kind as usize + 16) as *const u8, -1) {
            return Some(t);
        }
    }
    None
}
/// Where the part of the object that was asked for starts.
unsafe fn adjust(p: usize, t: usize) -> usize {
    let (m, v, d): (i32, i32, i32) = (get(t, 8), get(t, 12), get(t, 16));
    let mut q = p as isize + m as isize;
    if v >= 0 {
        q += v as isize;
        let table: usize = get(p + v as usize, 0);
        q += get::<i32>(table, d as usize) as isize;
    }
    q as usize
}
unsafe fn copy_object(h: usize, t: usize, r: &Record, frame: u64) {
    let at: i32 = get(h, 8);
    if at == 0 || t == 0 || get::<u32>(h, 4) == 0 {
        return;
    }
    let to = (frame as i64 + at as i64) as usize;
    let (object, base) = (r.info[1], r.info[3]);
    if get::<u32>(h, 0) & 8 != 0 {
        put(to, 0, adjust(object, t)); // caught by reference
    } else if get::<u32>(t, 0) & 1 != 0 {
        let n: u32 = get(t, 20);
        core::ptr::copy_nonoverlapping(object as *const u8, to as *mut u8, n as usize);
        if n == 8 && get::<usize>(to, 0) != 0 {
            put(to, 0, adjust(get(to, 0), t));
        }
    } else {
        let (n, copy): (u32, u32) = (get(t, 20), get(t, 24));
        let from = adjust(object, t);
        if copy == 0 {
            core::ptr::copy_nonoverlapping(from as *const u8, to as *mut u8, n as usize);
        } else if get::<u32>(t, 0) & 4 != 0 {
            let f: extern "win64" fn(usize, usize, i32) = core::mem::transmute(base + copy as usize);
            f(to, from, 1);
        } else {
            let f: extern "win64" fn(usize, usize) = core::mem::transmute(base + copy as usize);
            f(to, from);
        }
    }
}

unsafe fn handler(r: *mut Record, frame: u64, _c: *mut Context, d: *mut Dispatcher) -> i32 {
    let d = &mut *d;
    let f = Func { base: d.base, at: d.base + get::<u32>(d.data, 0) as usize };
    let begin: u32 = get(d.entry, 0);
    let part = f.catch_part(begin, frame);
    let real = part.map_or(frame, |p| p.0);
    let mut state = f.state_at(d.pc);
    // While a `catch` of this function runs, its state is kept in the frame.
    let help = f.u(28);
    if part.is_none() && help != 0 {
        let s: i32 = get(frame as usize, help);
        if s != -2 {
            state = s;
        }
    }
    if (*r).flags & ANY_UNWIND != 0 {
        if (*r).flags & TARGET == 0 {
            f.clean(state, part.map_or(-1, |p| p.1), real);
        }
        return 1;
    }
    let (n, t) = f.blocks();
    for i in 0..n {
        let b = t + i * 20;
        let (low, high): (i32, i32) = (get(b, 0), get(b, 4));
        if state < low || state > high {
            continue;
        }
        let (count, list): (u32, u32) = (get(b, 12), get(b, 16));
        for j in 0..count as usize {
            let h = f.base + list as usize + j * 20;
            let Some(kind) = accepts(&f, h, &*r) else { continue };
            copy_object(h, kind, &*r, real);
            let code = f.base + get::<u32>(h, 12) as usize;
            let start = *(*(own().dispatch as *const Dispatch)).ctx;
            let outside = f.leaves_to(low);
            // The `catch` runs below everything the exception left on the
            // stack; only then is that given up and the function goes on.
            let mut run = |c: &mut Context| {
                f.clean(state, outside, real);
                let old: i32 = if help != 0 { get(real as usize, help) } else { -2 };
                if help != 0 {
                    put(real as usize, help, outside);
                }
                let mut me = Caught { record: *r, outer: own().caught, rethrown: false };
                own().caught = &mut me as *mut _ as usize;
                // An exception out of the `catch` goes on from this function.
                let place = Dispatch { ctx: c, outer: own().dispatch };
                own().dispatch = &place as *const _ as usize;
                let g: extern "win64" fn(u64, u64) -> u64 = core::mem::transmute(code);
                let next = g(0, real);
                own().dispatch = place.outer;
                own().caught = me.outer;
                if help != 0 {
                    put(real as usize, help, old);
                }
                if !me.rethrown {
                    destroy(&me.record);
                }
                next
            };
            seh::unwind(&start, frame, 0, r, 0, Some(&mut run))
        }
    }
    1
}
unsafe fn destroy(r: &Record) {
    let (object, info, base) = (r.info[1], r.info[2], r.info[3]);
    let f: u32 = get(info, 4);
    if f != 0 {
        let f: extern "win64" fn(usize) = core::mem::transmute(base + f as usize);
        f(object);
    }
}

api! {
    __CxxFrameHandler(r: *mut Record, frame: u64, c: *mut Context, d: *mut Dispatcher) -> i32 { handler(r, frame, c, d) }
    __CxxFrameHandler2(r: *mut Record, frame: u64, c: *mut Context, d: *mut Dispatcher) -> i32 { handler(r, frame, c, d) }
    __CxxFrameHandler3(r: *mut Record, frame: u64, c: *mut Context, d: *mut Dispatcher) -> i32 { handler(r, frame, c, d) }
    __std_exception_copy(from: *const usize, to: *mut usize) {
        let (text, owned) = (*from, *from.add(1) as u8);
        if owned != 0 && text != 0 {
            let n = alen(text as *const u8) + 1;
            let p = heap::malloc(n);
            core::ptr::copy_nonoverlapping(text as *const u8, p as *mut u8, n);
            *to = p;
            *to.add(1) = 1;
        } else {
            *to = text;
            *to.add(1) = 0;
        }
    }
    __std_exception_destroy(p: *mut usize) {
        if *p.add(1) as u8 != 0 {
            heap::free(*p);
        }
        *p = 0;
        *p.add(1) = 0;
    }
    __std_terminate() { terminate() }
    __uncaught_exception() -> i32 { 0 }
    __uncaught_exceptions() -> i32 { 0 }
    terminate() { crate::stop("The program crashed", "It raised a C++ error that it did not handle.", 128) }
    _purecall() -> i32 { crate::stop("The program crashed", "It called a C++ function that has no body.", 128) }
    type_info_destroy(_this: usize) { }
    __std_type_info_destroy_list(_list: usize) { }
    __std_type_info_compare(a: usize, b: usize) -> i32 { crate::crt::strcmp((a + 9) as *const u8, (b + 9) as *const u8) }
    __std_type_info_name(t: usize, _list: usize) -> usize { t + 9 }
}
