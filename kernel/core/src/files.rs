//! Files, kept in memory.
//!
//! The firmware read the program folder of the boot disk before the kernel took
//! over: \REIMEI\APPS is drive "d" and \REIMEI\C is drive "c". What programs
//! write stays in memory. A storage driver that wants to keep it calls `watch`
//! once, then takes the changes one by one with `next_change`.
use crate::mem::{self, PAGE};
use crate::sync::SpinLock;
use crate::uefi::BootFile;
use alloc::collections::{BTreeMap, VecDeque};
use alloc::string::String;
use alloc::vec::Vec;
use core::ops::Bound::{Excluded, Unbounded};
use reimei_abi::*;

enum Data {
    Folder,
    /// Still where the firmware put it; copied on the first write.
    Boot(&'static [u8]),
    Pages(Vec<u64>, u64),
}
struct Node {
    path: String,
    data: Data,
    time: u64,
}
struct Store {
    nodes: BTreeMap<u32, Node>,
    /// Lower-case path to file number.
    names: BTreeMap<String, u32>,
    /// File numbers are never used twice, so an old one cannot reach a new file.
    next: u32,
    changes: Option<VecDeque<Change>>,
}
/// Something a storage driver has to repeat on the disk, in order. Paths start
/// with the drive, "c" or "d".
#[derive(PartialEq)]
#[allow(dead_code)]
pub enum Change {
    /// The file has new content: read it with `stat_id` and `read` when its turn
    /// comes. Listed once however often it was written. May be gone by then.
    Written(u32),
    Folder(String),
    Removed(String),
    /// Also moves everything inside, for a folder.
    Renamed(String, String),
}
static STORE: SpinLock<Store> = SpinLock::new(Store { nodes: BTreeMap::new(), names: BTreeMap::new(), next: 1, changes: None });
/// Memory files may not use, so that programs and the kernel can still run.
const KEEP_FREE: u64 = 64 << 20;
const MAX_NODES: usize = 50_000;

type R<T> = Result<T, i64>;

fn key(path: &str) -> R<String> {
    let bad = |c: &str| c.is_empty() || c == "." || c == "..";
    if path.len() > PATH_MAX || path.split('/').any(bad) || path.bytes().any(|b| b < 0x20) {
        return Err(ERR_INVALID);
    }
    Ok(path.to_ascii_lowercase())
}
fn now() -> u64 {
    let s = crate::display::shared();
    s.boot_unix + (crate::cpu::rdtsc() - s.boot_tsc) / s.tsc_hz.max(1)
}
fn room() -> bool {
    mem::FRAMES.lock().free > KEEP_FREE
}

impl Node {
    fn size(&self) -> u64 {
        match &self.data {
            Data::Folder => 0,
            Data::Boot(d) => d.len() as u64,
            Data::Pages(_, n) => *n,
        }
    }
    fn info(&self, id: u32) -> FileInfo {
        let mut i = FileInfo {
            id,
            flags: match self.data {
                Data::Folder => INFO_FOLDER,
                Data::Boot(_) => INFO_BOOT,
                _ => 0,
            },
            size: self.size(),
            time: self.time,
            path_len: self.path.len() as u32,
            pad: 0,
            path: [0; PATH_MAX],
        };
        i.path[..self.path.len()].copy_from_slice(self.path.as_bytes());
        i
    }
    unsafe fn free(&mut self) {
        if let Data::Pages(p, _) = core::mem::replace(&mut self.data, Data::Boot(&[])) {
            for f in p {
                mem::free_page(f);
            }
        }
    }
    /// Give the file its own pages and this length.
    unsafe fn set_size(&mut self, size: u64) -> R<()> {
        if let Data::Boot(d) = self.data {
            let keep = &d[..d.len().min(size as usize)];
            self.data = Data::Pages(Vec::new(), 0);
            if let Err(e) = self.set_size(size) {
                self.free();
                self.data = Data::Boot(d);
                return Err(e);
            }
            let Data::Pages(p, _) = &self.data else { return Err(ERR_INVALID) };
            for (page, part) in p.iter().zip(keep.chunks(PAGE as usize)) {
                core::ptr::copy_nonoverlapping(part.as_ptr(), *page as *mut u8, part.len());
            }
            return Ok(());
        }
        let Data::Pages(p, len) = &mut self.data else { return Err(ERR_INVALID) };
        let want = size.div_ceil(PAGE) as usize;
        if want > p.len() {
            let more = want - p.len();
            if more as u64 * PAGE > mem::FRAMES.lock().free.saturating_sub(KEEP_FREE) || p.try_reserve(more).is_err() {
                return Err(ERR_NO_MEMORY);
            }
            while p.len() < want {
                p.push(mem::alloc_page().ok_or(ERR_NO_MEMORY)?);
            }
        }
        while p.len() > want {
            if let Some(f) = p.pop() {
                mem::free_page(f);
            }
        }
        if size < *len && size % PAGE != 0 {
            // What is cut off must read as zero if the file grows again.
            let last = p[want - 1] + size % PAGE;
            core::ptr::write_bytes(last as *mut u8, 0, (PAGE - size % PAGE) as usize);
        }
        *len = size;
        Ok(())
    }
}

impl Store {
    fn note(&mut self, c: Change) {
        if let Some(q) = &mut self.changes {
            if !matches!(c, Change::Written(_)) || !q.contains(&c) {
                q.push_back(c);
            }
        }
    }
    fn add(&mut self, path: &str, data: Data, time: u64) -> R<u32> {
        let k = key(path)?;
        if let Some((parent, _)) = k.rsplit_once('/') {
            let p = self.names.get(parent).ok_or(ERR_NO_FOLDER)?;
            if !matches!(self.nodes[p].data, Data::Folder) {
                return Err(ERR_NO_FOLDER);
            }
        }
        if self.nodes.len() >= MAX_NODES || !room() {
            return Err(ERR_NO_MEMORY);
        }
        let id = self.next;
        self.next += 1;
        self.names.insert(k, id);
        self.note(if matches!(data, Data::Folder) { Change::Folder(path.into()) } else { Change::Written(id) });
        self.nodes.insert(id, Node { path: path.into(), data, time });
        Ok(id)
    }
    /// Does a folder have anything in it?
    fn has_children(&self, k: &str) -> bool {
        let prefix = alloc::format!("{k}/");
        self.names.range::<String, _>((Excluded(&prefix), Unbounded)).next().is_some_and(|(n, _)| n.starts_with(&prefix))
    }
}

/// Start keeping a list of changes for a storage driver.
#[allow(dead_code)]
pub fn watch() {
    STORE.lock().changes.get_or_insert_with(VecDeque::new);
}
#[allow(dead_code)]
pub fn next_change() -> Option<Change> {
    STORE.lock().changes.as_mut()?.pop_front()
}

pub fn init(files: &[BootFile]) {
    let t = now();
    let mut s = STORE.lock();
    // Sorted by path, so a folder comes before what is in it... except that
    // some characters sort before '/'. Folders first, then files.
    for folders in [true, false] {
        for f in files.iter().filter(|f| f.data.is_none() == folders) {
            let data = f.data.map_or(Data::Folder, Data::Boot);
            let _ = s.add(f.path, data, t);
        }
    }
}

pub unsafe fn open(path: &str, flags: u64) -> i64 {
    let k = match key(path) {
        Ok(k) => k,
        Err(e) => return e,
    };
    let t = now();
    let mut s = STORE.lock();
    if let Some(&id) = s.names.get(&k) {
        if flags & FILE_NEW != 0 {
            return ERR_EXISTS;
        }
        let Some(n) = s.nodes.get_mut(&id) else { return ERR_NOT_FOUND };
        let folder = matches!(n.data, Data::Folder);
        if folder != (flags & FILE_FOLDER != 0) {
            return ERR_DENIED;
        }
        if flags & FILE_TRUNCATE != 0 && !folder {
            n.free();
            n.data = Data::Pages(Vec::new(), 0);
            n.time = t;
            s.note(Change::Written(id));
        }
        return id as i64;
    }
    if flags & FILE_CREATE == 0 {
        return ERR_NOT_FOUND;
    }
    let data = if flags & FILE_FOLDER != 0 { Data::Folder } else { Data::Pages(Vec::new(), 0) };
    s.add(path, data, t).map_or_else(|e| e, |id| id as i64)
}
pub unsafe fn read(id: u32, at: u64, out: &mut [u8]) -> R<usize> {
    let s = STORE.lock();
    let n = s.nodes.get(&id).ok_or(ERR_NOT_FOUND)?;
    let size = n.size();
    if at >= size {
        return Ok(0);
    }
    let want = (out.len() as u64).min(size - at) as usize;
    match &n.data {
        Data::Folder => return Err(ERR_INVALID),
        Data::Boot(d) => out[..want].copy_from_slice(&d[at as usize..at as usize + want]),
        Data::Pages(p, _) => {
            let mut done = 0;
            while done < want {
                let a = at + done as u64;
                let m = ((PAGE - a % PAGE) as usize).min(want - done);
                let src = (p[(a / PAGE) as usize] + a % PAGE) as *const u8;
                core::ptr::copy_nonoverlapping(src, out.as_mut_ptr().add(done), m);
                done += m;
            }
        }
    }
    Ok(want)
}
pub unsafe fn write(id: u32, at: u64, src: &[u8]) -> R<usize> {
    let t = now();
    let mut s = STORE.lock();
    let n = s.nodes.get_mut(&id).ok_or(ERR_NOT_FOUND)?;
    let end = at.checked_add(src.len() as u64).ok_or(ERR_INVALID)?;
    if matches!(n.data, Data::Boot(_)) || end > n.size() {
        let size = n.size().max(end);
        n.set_size(size)?;
    }
    n.time = t;
    let Data::Pages(p, _) = &n.data else { return Err(ERR_INVALID) };
    let mut done = 0;
    while done < src.len() {
        let a = at + done as u64;
        let m = ((PAGE - a % PAGE) as usize).min(src.len() - done);
        let dst = (p[(a / PAGE) as usize] + a % PAGE) as *mut u8;
        core::ptr::copy_nonoverlapping(src.as_ptr().add(done), dst, m);
        done += m;
    }
    s.note(Change::Written(id));
    Ok(src.len())
}
pub unsafe fn resize(id: u32, size: u64) -> i64 {
    let mut s = STORE.lock();
    let Some(n) = s.nodes.get_mut(&id) else { return ERR_NOT_FOUND };
    if let Err(e) = n.set_size(size) {
        return e;
    }
    s.note(Change::Written(id));
    OK
}
pub fn set_time(id: u32, time: u64) -> i64 {
    match STORE.lock().nodes.get_mut(&id) {
        Some(n) => {
            n.time = time;
            OK
        }
        None => ERR_NOT_FOUND,
    }
}
pub fn stat_id(id: u32) -> R<FileInfo> {
    STORE.lock().nodes.get(&id).map(|n| n.info(id)).ok_or(ERR_NOT_FOUND)
}
pub fn stat(path: &str) -> R<FileInfo> {
    let k = key(path)?;
    let s = STORE.lock();
    let id = *s.names.get(&k).ok_or(ERR_NOT_FOUND)?;
    Ok(s.nodes[&id].info(id))
}
/// The first file or folder whose path comes after this one.
pub fn next(path: &str) -> R<FileInfo> {
    let k = path.to_ascii_lowercase();
    let s = STORE.lock();
    let (_, &id) = s.names.range::<String, _>((Excluded(&k), Unbounded)).next().ok_or(ERR_NOT_FOUND)?;
    Ok(s.nodes[&id].info(id))
}
pub unsafe fn remove(path: &str) -> i64 {
    let k = match key(path) {
        Ok(k) => k,
        Err(e) => return e,
    };
    let mut s = STORE.lock();
    if s.has_children(&k) || !k.contains('/') {
        return ERR_DENIED;
    }
    let Some(id) = s.names.remove(&k) else { return ERR_NOT_FOUND };
    if let Some(mut n) = s.nodes.remove(&id) {
        n.free();
        s.note(Change::Removed(path.into()));
    }
    OK
}
pub fn rename(from: &str, to: &str) -> i64 {
    let (a, b) = match (key(from), key(to)) {
        (Ok(a), Ok(b)) => (a, b),
        _ => return ERR_INVALID,
    };
    let mut s = STORE.lock();
    let Some(&id) = s.names.get(&a) else { return ERR_NOT_FOUND };
    if a != b && s.names.contains_key(&b) {
        return ERR_EXISTS;
    }
    let parent_ok = b.rsplit_once('/').and_then(|(p, _)| s.names.get(p)).is_some_and(|p| matches!(s.nodes[p].data, Data::Folder));
    let prefix = alloc::format!("{a}/");
    if !a.contains('/') || !parent_ok || b.starts_with(&prefix) {
        return ERR_NO_FOLDER;
    }
    // A folder takes everything in it along.
    let moved: Vec<(String, u32)> =
        s.names.range(prefix.clone()..).take_while(|(n, _)| n.starts_with(&prefix)).map(|(n, &i)| (n.clone(), i)).collect();
    if moved.iter().any(|(n, _)| n.len() - a.len() + b.len() > PATH_MAX) {
        return ERR_INVALID;
    }
    for (n, i) in moved {
        s.names.remove(&n);
        s.names.insert(alloc::format!("{b}{}", &n[a.len()..]), i);
        if let Some(node) = s.nodes.get_mut(&i) {
            node.path = alloc::format!("{to}{}", &node.path[from.len()..]);
        }
    }
    s.names.remove(&a);
    s.names.insert(b, id);
    if let Some(node) = s.nodes.get_mut(&id) {
        node.path = to.into();
    }
    s.note(Change::Renamed(from.into(), to.into()));
    OK
}
