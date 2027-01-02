//! Handles, and the things programs wait for.
use crate::thread::ThreadInfo;
use crate::winfs::Found;
use alloc::collections::BTreeMap;
use alloc::string::String;
use alloc::sync::Arc;
use alloc::vec::Vec;
use core::sync::atomic::{AtomicU32, Ordering::SeqCst};
use reimei_sdk::{sync, sync::Mutex, time};

pub struct FileObj {
    pub id: u32,
    pub pos: u64,
    pub path: String,
    pub append: bool,
    pub write: bool,
    pub delete: bool,
    pub folder: bool,
}
pub enum Obj {
    Event { manual: bool, set: bool },
    Sem { count: i32, max: i32 },
    Mutant { owner: u32, count: u32 },
    Timer { manual: bool, due: u64, period: u64 },
    Thread(Arc<ThreadInfo>),
    File(FileObj),
    /// 0 is input, 1 output, 2 errors.
    Console(u8),
    Null,
    Find(Vec<Found>, usize),
    /// Mapped file: file number (or 0 for plain memory), size, its memory.
    Map { file: u32, size: u64, write: bool, mem: usize },
    Key(String),
    Process,
}
pub type Shared = Arc<Mutex<Obj>>;
struct Table {
    slots: Vec<Option<Shared>>,
    names: BTreeMap<String, Shared>,
}
static TABLE: Mutex<Table> = Mutex::new(Table { slots: Vec::new(), names: BTreeMap::new() });
/// Held while the state of anything that can be waited for is looked at or changed.
static STATE: Mutex<()> = Mutex::new(());
/// Goes up each time something may have become ready.
static SIGNAL: AtomicU32 = AtomicU32::new(0);
static WAITERS: AtomicU32 = AtomicU32::new(0);

pub const WAIT_TIMEOUT: u32 = 258;
pub const INFINITE: u32 = u32::MAX;
pub const FAILED: u32 = u32::MAX;
pub const THIS_PROCESS: usize = usize::MAX;
pub const THIS_THREAD: usize = usize::MAX - 1;

fn add_shared(o: Shared) -> usize {
    let mut t = TABLE.lock();
    let i = match t.slots.iter().position(Option::is_none) {
        Some(i) => i,
        None => {
            t.slots.push(None);
            t.slots.len() - 1
        }
    };
    t.slots[i] = Some(o);
    (i + 1) * 4
}
pub fn add(o: Obj) -> usize {
    add_shared(Arc::new(Mutex::new(o)))
}
/// Create a named object, or open the one that has the name. True if it existed.
pub fn add_named(name: Option<String>, make: impl FnOnce() -> Obj) -> (usize, bool) {
    let Some(name) = name else { return (add(make()), false) };
    let old = TABLE.lock().names.get(&name).cloned();
    if let Some(o) = old {
        return (add_shared(o), true);
    }
    let o = Arc::new(Mutex::new(make()));
    TABLE.lock().names.insert(name, o.clone());
    (add_shared(o), false)
}
pub fn open_named(name: &str) -> Option<usize> {
    let o = TABLE.lock().names.get(name).cloned()?;
    Some(add_shared(o))
}
pub fn get(h: usize) -> Option<Shared> {
    if h == 0 || h % 4 != 0 {
        return None;
    }
    TABLE.lock().slots.get(h / 4 - 1)?.clone()
}
pub fn dup(h: usize) -> usize {
    match h {
        THIS_THREAD => add(Obj::Thread(crate::thread::current())),
        THIS_PROCESS => add(Obj::Process),
        _ => get(h).map_or(0, add_shared),
    }
}
pub fn close(h: usize) -> bool {
    if h >= THIS_THREAD {
        return true;
    }
    if h == 0 || h % 4 != 0 {
        return false;
    }
    let gone = TABLE.lock().slots.get_mut(h / 4 - 1).and_then(Option::take);
    let Some(o) = gone else { return false };
    if Arc::strong_count(&o) == 1 {
        if let Obj::File(f) = &*o.lock() {
            if f.delete {
                reimei_sdk::files::remove(&f.path);
            }
        }
    }
    true
}
/// Run `f` on the file behind a handle.
pub fn with_file<T>(h: usize, f: impl FnOnce(&mut FileObj) -> T) -> Option<T> {
    match &mut *get(h)?.lock() {
        Obj::File(x) => Some(f(x)),
        _ => None,
    }
}
/// Change something waitable, and let waiters look again.
pub fn change<T>(h: usize, f: impl FnOnce(&mut Obj) -> T) -> Option<T> {
    let o = get(h)?;
    let r = {
        let _s = STATE.lock();
        let r = f(&mut o.lock());
        r
    };
    notify();
    Some(r)
}
pub fn notify() {
    SIGNAL.fetch_add(1, SeqCst);
    if WAITERS.load(SeqCst) > 0 {
        sync::wake(&SIGNAL, u32::MAX);
    }
}

fn ready(o: &Obj, me: u32, now: u64) -> bool {
    match o {
        Obj::Event { set, .. } => *set,
        Obj::Sem { count, .. } => *count > 0,
        Obj::Mutant { owner, count } => *count == 0 || *owner == me,
        Obj::Timer { due, .. } => *due != 0 && now >= *due,
        Obj::Thread(t) => t.done.load(SeqCst) != 0,
        Obj::Console(0) => crate::console::has_input(),
        Obj::Process => false,
        _ => true,
    }
}
fn take(o: &mut Obj, me: u32, now: u64) {
    match o {
        Obj::Event { manual: false, set } => *set = false,
        Obj::Sem { count, .. } => *count -= 1,
        Obj::Mutant { owner, count } => {
            *owner = me;
            *count += 1;
        }
        Obj::Timer { manual: false, due, period } => *due = if *period > 0 { now + *period } else { 0 },
        _ => {}
    }
}
pub fn deadline(ms: u32) -> u64 {
    if ms == INFINITE {
        0
    } else {
        time::now() + time::from_us(ms as u64 * 1000)
    }
}
/// Wait for one of these, or all of them. Returns the index, WAIT_TIMEOUT or FAILED.
pub fn wait(handles: &[usize], all: bool, ms: u32) -> u32 {
    let me = crate::thread::id();
    let mut objs = Vec::with_capacity(handles.len());
    for &h in handles {
        let o = match h {
            THIS_PROCESS => Some(Arc::new(Mutex::new(Obj::Process))),
            _ => get(h),
        };
        match o {
            Some(o) => objs.push(o),
            None => return FAILED,
        }
    }
    let end = deadline(ms);
    loop {
        let seen = SIGNAL.load(SeqCst);
        let now = time::now();
        let mut until = end;
        {
            let _s = STATE.lock();
            if all {
                if objs.iter().all(|o| ready(&o.lock(), me, now)) {
                    objs.iter().for_each(|o| take(&mut o.lock(), me, now));
                    return 0;
                }
            } else if let Some(i) = objs.iter().position(|o| ready(&o.lock(), me, now)) {
                take(&mut objs[i].lock(), me, now);
                return i as u32;
            }
            for o in &objs {
                let t = match &*o.lock() {
                    Obj::Timer { due, .. } if *due != 0 => *due,
                    Obj::Console(0) => now + time::from_us(10_000),
                    _ => continue,
                };
                until = if until == 0 { t } else { until.min(t) };
            }
        }
        if end != 0 && now >= end {
            return WAIT_TIMEOUT;
        }
        WAITERS.fetch_add(1, SeqCst);
        sync::wait(&SIGNAL, seen, until);
        WAITERS.fetch_sub(1, SeqCst);
    }
}
