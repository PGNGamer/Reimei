//! Loading Windows program files: map, relocate, connect to functions.
use crate::thread::{self, teb, TLS_POINTERS};
use crate::util::*;
use crate::{heap, kernel32, stop, vm, winfs, Export};
use alloc::collections::BTreeMap;
use alloc::format;
use alloc::string::{String, ToString};
use alloc::vec::Vec;
use core::sync::atomic::{AtomicUsize, Ordering::SeqCst};
use reimei_sdk::{files, log, sync::Mutex};

pub const MAX_TLS: usize = 64;

#[derive(Clone)]
pub struct Module {
    pub base: usize,
    pub size: usize,
    pub path: String,
    /// Lower-case file name.
    pub name: String,
    entry: usize,
    /// Exception table: address and number of entries.
    pdata: (usize, usize),
    /// Thread-local data: index, start, length, length of zeroes after it.
    tls: Option<(usize, usize, usize, usize)>,
    callbacks: usize,
    builtin: bool,
    subsystem: u16,
}
pub static MODULES: Mutex<Vec<Module>> = Mutex::new(Vec::new());
static MAIN: AtomicUsize = AtomicUsize::new(0);
static TABLE: Mutex<BTreeMap<&'static str, usize>> = Mutex::new(BTreeMap::new());
static MISSING: Mutex<Vec<(String, usize)>> = Mutex::new(Vec::new());

/// Library names this runtime answers to.
const BUILTIN: &[&str] = &[
    "kernel32.dll", "kernelbase.dll", "ntdll.dll", "user32.dll", "gdi32.dll", "msvcrt.dll", "ucrtbase.dll", "advapi32.dll",
    "shell32.dll", "shlwapi.dll", "ole32.dll", "oleaut32.dll", "winmm.dll", "version.dll", "vcruntime140.dll",
    "bcryptprimitives.dll", "bcrypt.dll", "userenv.dll", "comctl32.dll", "imm32.dll", "psapi.dll", "msvcr100.dll", "msvcr120.dll",
];
fn builtin(name: &str) -> bool {
    BUILTIN.contains(&name) || name.starts_with("api-ms-win-crt-") || name.starts_with("api-ms-win-core-")
}
fn ordinal(dll: &str, n: u16) -> Option<&'static str> {
    Some(match (dll, n) {
        ("oleaut32.dll", 2) => "SysAllocString",
        ("oleaut32.dll", 4) => "SysAllocStringLen",
        ("oleaut32.dll", 6) => "SysFreeString",
        ("oleaut32.dll", 7) => "SysStringLen",
        ("oleaut32.dll", 8) => "VariantInit",
        ("oleaut32.dll", 9) => "VariantClear",
        ("oleaut32.dll", 10) => "VariantCopy",
        ("oleaut32.dll", 149) => "SysStringByteLen",
        ("oleaut32.dll", 150) => "SysAllocStringByteLen",
        ("comctl32.dll", 17) => "InitCommonControls",
        _ => return None,
    })
}

fn fill_table() {
    let mut t = TABLE.lock();
    let lists: [&[Export]; 13] = [
        kernel32::EXPORTS, crate::crt::EXPORTS, crate::crt::DATA, crate::stdio::EXPORTS, crate::printf::EXPORTS, crate::printf::VARIADIC,
        crate::math::EXPORTS, crate::seh::EXPORTS, crate::seh::RAW, crate::cxx::EXPORTS, crate::user::EXPORTS, crate::gdi::EXPORTS,
        crate::advapi::EXPORTS,
    ];
    for l in lists {
        for e in l {
            t.insert(e.0, e.1 as usize);
        }
    }
    for list in [crate::crt::ALIASES, crate::user::ALIASES] {
        for &(alias, of) in list {
            if let Some(&f) = t.get(of) {
                t.insert(alias, f);
            }
        }
    }
}
pub fn lookup(name: &str) -> Option<usize> {
    TABLE.lock().get(name).copied()
}

/// Called in place of a function this runtime does not have.
unsafe extern "win64" fn missing(i: usize) -> ! {
    let name = MISSING.lock().get(i).map_or(String::new(), |m| m.0.clone());
    stop(
        "This program needs something Reimei does not have yet",
        &format!("It called a Windows function that is not written yet:\n\n{name}\n\nThe program was stopped. Nothing else is affected."),
        120,
    )
}
/// A small piece of code that calls `missing(i)`.
unsafe fn missing_stub(name: String) -> usize {
    static PAGE: Mutex<(usize, usize)> = Mutex::new((0, 0));
    let mut m = MISSING.lock();
    if let Some(e) = m.iter().find(|e| e.0 == name) {
        return e.1;
    }
    let mut p = PAGE.lock();
    if p.0 == 0 || p.1 + 32 > 0x1_0000 {
        *p = (vm::alloc_kind(0x1_0000, true, 0x40, vm::MEM_PRIVATE, 0), 0);
    }
    let at = p.0 + p.1;
    p.1 += 32;
    // and rsp, -16; sub rsp, 32; mov ecx, i; mov rax, missing; call rax
    put(at, 0, [0x48u8, 0x83, 0xE4, 0xF0, 0x48, 0x83, 0xEC, 0x20, 0xB9]);
    put(at, 9, m.len() as u32);
    put(at, 13, [0x48u8, 0xB8]);
    put(at, 15, missing as *const () as usize);
    put(at, 23, [0xFFu8, 0xD0]);
    m.push((name, at));
    at
}

pub fn main_base() -> usize {
    MAIN.load(SeqCst)
}
pub fn by_addr(a: usize) -> Option<Module> {
    MODULES.lock().iter().find(|m| a >= m.base && a < m.base + m.size).cloned()
}
pub fn by_base(b: usize) -> Option<Module> {
    let b = if b == 0 { main_base() } else { b };
    MODULES.lock().iter().find(|m| m.base == b).cloned()
}
fn dll_name(name: &str) -> String {
    let mut n = winfs::file_name(name).to_ascii_lowercase();
    if !n.contains('.') {
        n.push_str(".dll");
    }
    n.trim_end_matches('.').to_string()
}
pub fn by_name(name: &str) -> Option<Module> {
    let n = dll_name(name);
    MODULES.lock().iter().find(|m| m.name == n).cloned()
}
/// Exception table entry for a code address: (module base, entry address).
pub fn function_entry(pc: usize) -> Option<(usize, usize)> {
    let (base, table, n) = MODULES.lock().iter().find(|m| pc >= m.base && pc < m.base + m.size).map(|m| (m.base, m.pdata.0, m.pdata.1))?;
    let rva = (pc - base) as u32;
    let (mut lo, mut hi) = (0, n);
    while lo < hi {
        let mid = (lo + hi) / 2;
        let e = table + mid * 12;
        let (begin, end): (u32, u32) = unsafe { (get(e, 0), get(e, 4)) };
        if rva < begin {
            hi = mid;
        } else if rva >= end {
            lo = mid + 1;
        } else {
            return Some((base, e));
        }
    }
    None
}

/// Find an exported function of a loaded module.
pub fn export(m: &Module, name: Result<&str, u16>) -> Option<usize> {
    if m.builtin {
        return match name {
            Ok(n) => lookup(n),
            Err(o) => ordinal(&m.name, o).and_then(lookup),
        };
    }
    unsafe {
        let pe = m.base + get::<u32>(m.base, 0x3C) as usize;
        let (rva, size): (u32, u32) = (get(pe, 24 + 112), get(pe, 24 + 116));
        if rva == 0 || size == 0 {
            return None;
        }
        let d = m.base + rva as usize;
        let (first, nf, nn): (u32, u32, u32) = (get(d, 16), get(d, 20), get(d, 24));
        let (funcs, names, ords): (u32, u32, u32) = (get(d, 28), get(d, 32), get(d, 36));
        let i = match name {
            Err(o) => (o as u32).checked_sub(first)?,
            Ok(n) => {
                let at = (0..nn as usize).find(|&i| {
                    let p = m.base + get::<u32>(m.base + names as usize, i * 4) as usize;
                    aslice(p as *const u8, -1) == n.as_bytes()
                })?;
                get::<u16>(m.base + ords as usize, at * 2) as u32
            }
        };
        if i >= nf {
            return None;
        }
        let f = get::<u32>(m.base + funcs as usize, i as usize * 4);
        if f == 0 {
            return None;
        }
        if f >= rva && f < rva + size {
            // Passed on to another library: "OTHER.Name" or "OTHER.#5".
            let s = cs((m.base + f as usize) as *const u8);
            let (dll, n) = s.rsplit_once('.')?;
            let other = load(dll, false).ok()?;
            return match n.strip_prefix('#') {
                Some(o) => export(&other, Err(o.parse().ok()?)),
                None => export(&other, Ok(n)),
            };
        }
        Some(m.base + f as usize)
    }
}

/// A library this runtime answers for. It gets a page that looks like one.
fn load_builtin(name: &str) -> Module {
    let base = vm::alloc(4096);
    unsafe {
        put(base, 0, 0x5A4Du16);
        put(base, 0x3C, 0x80u32);
        put(base, 0x80, 0x4550u32);
        put(base, 0x84, 0x8664u16);
        put(base, 0x94, 240u16);
        put(base, 0x98, 0x20Bu16);
        put(base, 0x98 + 56, 4096u32);
        put(base, 0x98 + 108, 16u32);
    }
    let m = Module {
        base,
        size: 4096,
        path: format!("c/windows/system32/{name}"),
        name: name.into(),
        entry: 0,
        pdata: (0, 0),
        tls: None,
        callbacks: 0,
        builtin: true,
        subsystem: 0,
    };
    MODULES.lock().push(m.clone());
    m
}

/// Load a library by name or path. The error is text for the person.
pub fn load(name: &str, init: bool) -> Result<Module, String> {
    if let Some(m) = by_name(name) {
        return Ok(m);
    }
    let n = dll_name(name);
    let app = winfs::parent(&crate::PROGRAM.lock().path).to_string();
    let mut places = Vec::new();
    if name.contains(['\\', '/']) {
        places.extend(winfs::native(name));
    }
    places.push(format!("{app}/{n}"));
    // A program may bring its own copy of a library, but not of the basic ones.
    if !builtin(&n) {
        places.extend(winfs::native(&n));
        places.push(format!("c/windows/system32/{n}"));
        for p in &places {
            if files::stat(p).is_ok() {
                let m = load_file(p)?;
                if init {
                    unsafe { start_library(&m)? };
                }
                return Ok(m);
            }
        }
        let why = match n.as_str() {
            "opengl32.dll" | "vulkan-1.dll" | "d3d9.dll" | "d3d11.dll" | "d3d12.dll" | "dxgi.dll" | "ddraw.dll" | "d3d8.dll" =>
                "That is 3D graphics, which needs a graphics card driver. Reimei does not have one yet.",
            "mscoree.dll" => "That is the .NET system, which Reimei does not have.",
            "ws2_32.dll" | "wsock32.dll" | "wininet.dll" | "winhttp.dll" => "That is networking, which Reimei does not have yet.",
            "dsound.dll" | "xaudio2_9.dll" | "xaudio2_7.dll" => "That is sound, which Reimei does not have yet.",
            _ => "If the program came with this file, put it in the same folder as the program.",
        };
        return Err(format!("It needs {n}, which was not found.\n\n{why}"));
    }
    Ok(load_builtin(&n))
}

/// Check a file and say, in plain words, what is wrong with it if it cannot run.
fn check(d: &[u8]) -> Result<usize, String> {
    let bad = || String::from("This file is damaged, or is not a Windows program.");
    let r32 = |at: usize| d.get(at..at + 4).map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]));
    let r16 = |at: usize| d.get(at..at + 2).map(|b| u16::from_le_bytes([b[0], b[1]]));
    if d.get(..2) != Some(b"MZ") {
        return Err(bad());
    }
    let pe = r32(0x3C).ok_or_else(bad)? as usize;
    if pe > d.len() || r32(pe) != Some(0x4550) {
        return Err(if pe == 0 || r32(pe).is_none() { bad() } else { "This is a program for MS-DOS or 16-bit Windows. Reimei runs 64-bit Windows programs.".into() });
    }
    match r16(pe + 4).ok_or_else(bad)? {
        0x8664 => {}
        0x14C => {
            let net = r32(pe + 24 + 96 + 14 * 8).unwrap_or(0) != 0;
            return Err(if net {
                "This is a .NET program. It needs Microsoft's .NET system, which Reimei does not have.".into()
            } else {
                "This is a 32-bit Windows program. Reimei runs 64-bit ones only for now. If the program has a 64-bit (x64) version, use that.".into()
            });
        }
        0xAA64 | 0x1C0 | 0x1C4 => return Err("This program is for ARM processors. Look for the x64 version.".into()),
        _ => return Err(bad()),
    }
    if r16(pe + 24) != Some(0x20B) || r32(pe + 24 + 108).unwrap_or(0) < 10 || d.len() < pe + 24 + 240 {
        return Err(bad());
    }
    if r32(pe + 24 + 112 + 14 * 8).unwrap_or(0) != 0 {
        return Err("This is a .NET program. It needs Microsoft's .NET system, which Reimei does not have.".into());
    }
    Ok(pe)
}

pub fn load_file(path: &str) -> Result<Module, String> {
    let d = files::read(path).map_err(|_| format!("{} could not be read.", winfs::windows(path)))?;
    let pe = check(&d)?;
    unsafe { map_file(path, &d, pe) }
}

unsafe fn map_file(path: &str, d: &[u8], pe: usize) -> Result<Module, String> {
    let bad = || String::from("This file is damaged.");
    let f = d.as_ptr() as usize;
    let opt = pe + 24;
    let (sections, opt_size): (u16, u16) = (get(f, pe + 6), get(f, pe + 20));
    let (entry, prefer): (u32, u64) = (get(f, opt + 16), get(f, opt + 24));
    let (size, heads): (u32, u32) = (get(f, opt + 56), get(f, opt + 60));
    let size = size as usize;
    let dirs = get::<u32>(f, opt + 108).min(16) as usize;
    let dir = |i: usize| -> (usize, usize) {
        if i >= dirs || opt + 120 + i * 8 > d.len() {
            return (0, 0);
        }
        (get::<u32>(f, opt + 112 + i * 8) as usize, get::<u32>(f, opt + 116 + i * 8) as usize)
    };
    if size == 0 || size > 1 << 30 {
        return Err(bad());
    }
    let base = vm::alloc_kind(size, true, 0x40, vm::MEM_IMAGE, 0);
    if base == 0 {
        return Err("There is not enough free memory to load it.".into());
    }
    // Any address read from the file is checked against the mapped size.
    let inside = |rva: usize, n: usize| rva.checked_add(n).is_some_and(|e| e <= size);
    let heads = (heads as usize).min(d.len()).min(size);
    core::ptr::copy_nonoverlapping(f as *const u8, base as *mut u8, heads);
    let mut prot = Vec::new();
    for i in 0..sections as usize {
        let s = pe + 24 + opt_size as usize + i * 40;
        if s + 40 > d.len() {
            return Err(bad());
        }
        let (vsize, va, raw, at): (u32, u32, u32, u32) = (get(f, s + 8), get(f, s + 12), get(f, s + 16), get(f, s + 20));
        let flags: u32 = get(f, s + 36);
        let n = if vsize == 0 { raw } else { vsize.min(raw) } as usize;
        let span = vsize.max(raw) as usize;
        let (va, at) = (va as usize, at as usize);
        if n > 0 {
            if !inside(va, n) || at.checked_add(n).is_none_or(|e| e > d.len()) {
                return Err(bad());
            }
            core::ptr::copy_nonoverlapping((f + at) as *const u8, (base + va) as *mut u8, n);
        }
        let p = match (flags >> 29 & 1 != 0, flags >> 31 != 0) {
            (true, true) => 0x40,
            (true, false) => 0x20,
            (false, true) => 4,
            _ => 2,
        };
        prot.push((va, span.min(size.saturating_sub(va)), p));
    }
    // Fix addresses for where the program really is.
    let delta = (base as u64).wrapping_sub(prefer);
    let (mut at, len) = dir(5);
    if len == 0 {
        vm::free(base);
        return Err("This program only works at one fixed place in memory, which Reimei uses itself. It cannot run yet.".into());
    }
    let end = at + len;
    while at + 8 <= end && inside(at, 8) {
        let (page, n): (u32, u32) = (get(base, at), get(base, at + 4));
        if n < 8 || !inside(at, n as usize) {
            break;
        }
        for i in 0..(n as usize - 8) / 2 {
            let e: u16 = get(base, at + 8 + i * 2);
            let to = page as usize + (e & 0xFFF) as usize;
            if e >> 12 == 10 && inside(to, 8) {
                put(base, to, get::<u64>(base, to).wrapping_add(delta));
            }
        }
        at += n as usize;
    }
    put(base, opt + 24, base);
    let (ex, exn) = dir(3);
    let mut m = Module {
        base,
        size,
        path: path.into(),
        name: winfs::file_name(path).to_ascii_lowercase(),
        entry: if entry == 0 { 0 } else { base + entry as usize },
        pdata: if inside(ex, exn) { (base + ex, exn / 12) } else { (0, 0) },
        tls: None,
        callbacks: 0,
        builtin: false,
        subsystem: get(f, opt + 68),
    };
    let (tls, tlsn) = dir(9);
    if tlsn >= 40 && inside(tls, 40) {
        static NEXT: AtomicUsize = AtomicUsize::new(0);
        let i = NEXT.fetch_add(1, SeqCst);
        if i >= MAX_TLS {
            return Err("It uses too many libraries with thread-local data.".into());
        }
        let (a, b, index, calls): (usize, usize, usize, usize) = (get(base, tls), get(base, tls + 8), get(base, tls + 16), get(base, tls + 24));
        if index >= base && index + 4 <= base + size {
            put(index, 0, i as u32);
        }
        m.tls = Some((i, a, b.saturating_sub(a), get::<u32>(base, tls + 32) as usize));
        m.callbacks = calls;
    }
    MODULES.lock().push(m.clone());
    // Connect it to the functions it uses.
    let (imp, impn) = dir(1);
    let mut lacking = 0;
    if impn > 0 {
        let mut d = imp;
        while inside(d, 20) {
            let (names, name, slots): (u32, u32, u32) = (get(base, d), get(base, d + 12), get(base, d + 16));
            d += 20;
            if name == 0 {
                break;
            }
            if !inside(name as usize, 1) {
                return Err(bad());
            }
            let dll = cs((base + name as usize) as *const u8);
            let lib = load(&dll, false)?;
            let (names, slots) = (if names != 0 { names } else { slots } as usize, slots as usize);
            let mut i = 0;
            while inside(names + i * 8, 8) && inside(slots + i * 8, 8) {
                let v: u64 = get(base, names + i * 8);
                if v == 0 {
                    break;
                }
                let (what, found) = if v >> 63 != 0 {
                    (format!("number {}", v as u16), export(&lib, Err(v as u16)))
                } else if inside(v as usize, 3) {
                    let n = cs((base + v as usize + 2) as *const u8);
                    let f = export(&lib, Ok(&n));
                    (n, f)
                } else {
                    return Err(bad());
                };
                let to = found.unwrap_or_else(|| {
                    log!("windows: not available: {} in {}", what, dll);
                    lacking += 1;
                    missing_stub(format!("{what} ({dll})"))
                });
                put(base, slots + i * 8, to);
                i += 1;
            }
        }
    }
    for (va, n, p) in prot {
        if n > 0 {
            vm::protect(base + va, n, p);
        }
    }
    log!("windows: loaded {} at {:#x}, {} KiB, {} missing functions", m.name, base, size / 1024, lacking);
    Ok(m)
}

/// Give this thread its copy of a module's thread-local data.
unsafe fn give_tls(m: &Module) {
    if let Some((i, from, len, zero)) = m.tls {
        let list: usize = get(teb(), TLS_POINTERS);
        if get::<usize>(list, i * 8) == 0 {
            let p = heap::zalloc(len + zero + 16);
            core::ptr::copy_nonoverlapping(from as *const u8, p as *mut u8, len);
            put(list, i * 8, p);
        }
    }
}
unsafe fn callbacks(m: &Module, why: u32) {
    let mut p = m.callbacks;
    while p != 0 && get::<usize>(p, 0) != 0 {
        let f: extern "win64" fn(usize, u32, usize) = core::mem::transmute(get::<usize>(p, 0));
        f(m.base, why, 0);
        p += 8;
    }
}
unsafe fn library_main(m: &Module, why: u32) -> bool {
    if m.entry == 0 || m.base == main_base() || m.builtin {
        return true;
    }
    let f: extern "win64" fn(usize, u32, usize) -> i32 = core::mem::transmute(m.entry);
    f(m.base, why, usize::from(why == 1)) != 0
}
/// Initialise a library that was loaded while running, and what it brought in.
unsafe fn start_library(m: &Module) -> Result<(), String> {
    static STARTED: Mutex<Vec<usize>> = Mutex::new(Vec::new());
    // What it needs was loaded after it, so go from the newest to this one.
    let list: Vec<Module> = MODULES.lock().iter().rev().filter(|x| !x.builtin && x.base != main_base()).cloned().collect();
    for x in list {
        if STARTED.lock().contains(&x.base) {
            continue;
        }
        STARTED.lock().push(x.base);
        give_tls(&x);
        callbacks(&x, 1);
        if !library_main(&x, 1) {
            return Err(format!("{} could not start.", m.name));
        }
    }
    Ok(())
}
/// A thread starts or ends.
pub unsafe fn attach_thread(start: bool) {
    let list: Vec<Module> = MODULES.lock().iter().filter(|m| !m.builtin).cloned().collect();
    for m in &list {
        if start {
            give_tls(m);
        }
        callbacks(m, if start { 2 } else { 3 });
        library_main(m, if start { 2 } else { 3 });
    }
}

/// Load and start the program. Runs on its first thread.
pub extern "sysv64" fn start(_: usize) {
    unsafe {
        fill_table();
        let (path, args) = {
            let p = crate::PROGRAM.lock();
            (p.path.clone(), p.args.clone())
        };
        *winfs::CWD.lock() = winfs::parent(&path).to_string();
        let name = winfs::file_name(&path).to_string();
        let title = format!("{name} cannot run on Reimei");
        // Arguments can also come from a text file next to the program.
        let args = if args.is_empty() { files::read(&format!("{path}.args")).map_or(args, |a| from_a(&a).trim().to_string()) } else { args };
        let m = match load_file(&path) {
            Ok(m) => m,
            Err(e) => stop(&title, &e, 2),
        };
        MAIN.store(m.base, SeqCst);
        kernel32::set_up(&path, &args, m.base);
        load("kernel32.dll", false).ok();
        load("ntdll.dll", false).ok();
        crate::console::start(m.subsystem == 3);
        crate::user::start();
        if let Err(e) = start_library(&m) {
            stop(&title, &e, 2);
        }
        give_tls(&m);
        callbacks(&m, 1);
        log!("windows: running {}", name);
        let f: extern "win64" fn(usize) -> u32 = core::mem::transmute(m.entry);
        let code = if m.entry == 0 { 0 } else { f(thread::PEB_AT.load(SeqCst)) };
        kernel32::ExitProcess(code)
    }
}

// Resources: a three-level tree of type, name and language.
unsafe fn res_find(dir: usize, root: usize, id: usize, names: bool) -> Option<u32> {
    let (named, ids): (u16, u16) = (get(dir, 12), get(dir, 14));
    for i in 0..(named + ids) as usize {
        let (n, to): (u32, u32) = (get(dir, 16 + i * 8), get(dir, 20 + i * 8));
        if id == usize::MAX {
            return Some(to);
        }
        if n >> 31 != 0 {
            let p = root + (n & 0x7FFF_FFFF) as usize;
            let s = from_w(wslice((p + 2) as *const u16, get::<u16>(p, 0) as isize));
            let want = if names { ws(id as *const u16) } else { cs(id as *const u8) };
            if !is_int(id) && s.eq_ignore_ascii_case(&want) {
                return Some(to);
            }
        } else if is_int(id) && n as usize == id {
            return Some(to);
        }
    }
    None
}
/// Returns the address of the entry that describes the resource.
pub unsafe fn resource(module: usize, kind: usize, name: usize, wide: bool) -> Option<usize> {
    let m = by_base(module).filter(|m| !m.builtin)?;
    let pe = m.base + get::<u32>(m.base, 0x3C) as usize;
    let rva: u32 = get(pe, 24 + 112 + 16);
    if rva == 0 {
        return None;
    }
    let root = m.base + rva as usize;
    let at = |t: u32| root + (t & 0x7FFF_FFFF) as usize;
    let d = at(res_find(root, root, kind, wide)?);
    let d = at(res_find(d, root, name, wide)?);
    Some(at(res_find(d, root, usize::MAX, wide)?))
}
