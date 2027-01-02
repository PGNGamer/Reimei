//! Files. They live in memory until the PC is switched off; see `abi`.
use crate::abi::{self, sys, FileInfo, PATH_MAX};
use crate::{syscall, syscall4};
use alloc::vec::Vec;

const CHUNK: usize = 256 * 1024;

pub fn path(i: &FileInfo) -> &str {
    core::str::from_utf8(&i.path[..i.path_len as usize]).unwrap_or("")
}
fn empty() -> FileInfo {
    FileInfo { id: 0, flags: 0, size: 0, time: 0, path_len: 0, pad: 0, path: [0; PATH_MAX] }
}
fn info(r: impl FnOnce(u64) -> i64) -> Result<FileInfo, i64> {
    let mut i = empty();
    match r(&mut i as *mut _ as u64) {
        e if e < 0 => Err(e),
        _ => Ok(i),
    }
}
pub fn stat(p: &str) -> Result<FileInfo, i64> {
    info(|o| unsafe { syscall(sys::FILE_STAT, p.as_ptr() as u64, p.len() as u64, o) })
}
pub fn stat_id(id: u32) -> Result<FileInfo, i64> {
    info(|o| unsafe { syscall(sys::FILE_STAT_ID, id as u64, 0, o) })
}
/// The next file or folder after this path, in order of lower-case path.
pub fn next(p: &str) -> Result<FileInfo, i64> {
    info(|o| unsafe { syscall(sys::FILE_NEXT, p.as_ptr() as u64, p.len() as u64, o) })
}
pub fn is_folder(i: &FileInfo) -> bool {
    i.flags & abi::INFO_FOLDER != 0
}
pub fn open(p: &str, flags: u64) -> Result<u32, i64> {
    match unsafe { syscall(sys::FILE_OPEN, p.as_ptr() as u64, p.len() as u64, flags) } {
        e if e < 0 => Err(e),
        id => Ok(id as u32),
    }
}
pub fn read_at(id: u32, at: u64, out: &mut [u8]) -> Result<usize, i64> {
    let mut done = 0;
    while done < out.len() {
        let n = (out.len() - done).min(CHUNK);
        let r = unsafe { syscall4(sys::FILE_READ, id as u64, at + done as u64, out.as_mut_ptr().add(done) as u64, n as u64) };
        if r < 0 {
            return Err(r);
        }
        done += r as usize;
        if (r as usize) < n {
            break;
        }
    }
    Ok(done)
}
pub fn write_at(id: u32, at: u64, src: &[u8]) -> Result<usize, i64> {
    let mut done = 0;
    while done < src.len() {
        let n = (src.len() - done).min(CHUNK);
        let r = unsafe { syscall4(sys::FILE_WRITE, id as u64, at + done as u64, src.as_ptr().add(done) as u64, n as u64) };
        if r < 0 {
            return Err(r);
        }
        done += r as usize;
        if (r as usize) < n {
            break;
        }
    }
    Ok(done)
}
pub fn resize(id: u32, size: u64) -> i64 {
    unsafe { syscall(sys::FILE_RESIZE, id as u64, size, 0) }
}
pub fn set_time(id: u32, unix: u64) {
    unsafe { syscall(sys::FILE_SET_TIME, id as u64, unix, 0) };
}
pub fn remove(p: &str) -> i64 {
    unsafe { syscall(sys::FILE_REMOVE, p.as_ptr() as u64, p.len() as u64, 0) }
}
pub fn rename(a: &str, b: &str) -> i64 {
    unsafe { syscall4(sys::FILE_RENAME, a.as_ptr() as u64, a.len() as u64, b.as_ptr() as u64, b.len() as u64) }
}
pub fn read(p: &str) -> Result<Vec<u8>, i64> {
    let i = stat(p)?;
    if is_folder(&i) {
        return Err(abi::ERR_DENIED);
    }
    let mut v = Vec::new();
    v.try_reserve_exact(i.size as usize).map_err(|_| abi::ERR_NO_MEMORY)?;
    v.resize(i.size as usize, 0);
    let n = read_at(i.id, 0, &mut v)?;
    v.truncate(n);
    Ok(v)
}
/// Create a file, or replace its content.
pub fn write(p: &str, data: &[u8]) -> Result<(), i64> {
    let id = open(p, abi::FILE_CREATE | abi::FILE_TRUNCATE)?;
    match write_at(id, 0, data)? {
        n if n == data.len() => Ok(()),
        _ => Err(abi::ERR_NO_MEMORY),
    }
}
/// Create a folder and the folders it is in.
pub fn make_folders(p: &str) -> Result<(), i64> {
    for (i, _) in p.match_indices('/').chain([(p.len(), "")]) {
        open(&p[..i], abi::FILE_CREATE | abi::FILE_FOLDER)?;
    }
    Ok(())
}
/// Replace this program with a Windows program or installer.
pub fn run_windows(path: &str, args: &str) -> i64 {
    unsafe { syscall4(sys::RUN_WINDOWS, path.as_ptr() as u64, path.len() as u64, args.as_ptr() as u64, args.len() as u64) }
}
