//! Windows paths on Reimei's file store: `D:\x\y` is "d/x/y".
use crate::util::*;
use alloc::format;
use alloc::string::{String, ToString};
use alloc::vec::Vec;
use reimei_sdk::abi::*;
use reimei_sdk::{files, shared, sync::Mutex, time};

/// Current folder, as a store path.
pub static CWD: Mutex<String> = Mutex::new(String::new());

pub fn file_name(p: &str) -> &str {
    p.rsplit(['/', '\\']).next().unwrap_or(p)
}
pub fn parent(p: &str) -> &str {
    p.rsplit_once('/').map_or("", |x| x.0)
}
/// Turn what a program calls a file into a store path.
pub fn native(p: &str) -> Option<String> {
    let p = p.replace('\\', "/");
    let p = p.strip_prefix("//?/").or(p.strip_prefix("//./")).unwrap_or(&p);
    let p = p.trim_matches('"');
    if p.starts_with("//") {
        return None; // another computer
    }
    let b = p.as_bytes();
    let mut parts: Vec<&str> = Vec::new();
    let cwd = CWD.lock().clone();
    let rest = if b.len() >= 2 && b[1] == b':' {
        if !b[0].is_ascii_alphabetic() {
            return None;
        }
        let drive = &p[..1];
        let rest = &p[2..];
        if !rest.starts_with('/') && cwd[..1].eq_ignore_ascii_case(drive) {
            parts.extend(cwd.split('/'));
        } else {
            parts.push(drive);
        }
        rest
    } else if b.first() == Some(&b'/') {
        parts.push(&cwd[..1]);
        p
    } else {
        parts.extend(cwd.split('/'));
        p
    };
    for c in rest.split('/') {
        match c {
            "" | "." => {}
            ".." => {
                if parts.len() > 1 {
                    parts.pop();
                }
            }
            c => {
                let t = c.trim_end_matches([' ', '.']);
                parts.push(if t.is_empty() { c } else { t });
            }
        }
    }
    let mut s = parts.join("/");
    s[..1].make_ascii_lowercase();
    Some(s)
}
/// The other way: "d/x" to `D:\x`.
pub fn windows(p: &str) -> String {
    let (d, rest) = p.split_at(p.len().min(1));
    let rest = rest.replace('/', "\\");
    format!("{}:{}", d.to_ascii_uppercase(), if rest.is_empty() { "\\" } else { &rest })
}
pub fn win_error(e: i64) -> u32 {
    match e {
        ERR_NOT_FOUND => 2,
        ERR_NO_FOLDER => 3,
        ERR_DENIED => 5,
        ERR_EXISTS => 183,
        ERR_NO_MEMORY => 112,
        _ => 123,
    }
}

// Time. Windows counts 100 ns steps since 1601.
pub const EPOCH: u64 = 11_644_473_600;
pub fn now_100ns() -> u64 {
    let s = shared();
    let t = (time::now() - s.boot_tsc) as u128 * 10_000_000 / s.tsc_hz as u128;
    (s.boot_unix + EPOCH) * 10_000_000 + t as u64
}
pub fn filetime(unix: u64) -> u64 {
    (unix + EPOCH) * 10_000_000
}
pub fn unix(filetime: u64) -> u64 {
    (filetime / 10_000_000).saturating_sub(EPOCH)
}
pub fn attributes(i: &FileInfo) -> u32 {
    if files::is_folder(i) {
        0x10
    } else {
        0x80
    }
}

pub struct Found {
    pub name: String,
    pub info: FileInfo,
}
/// `*` and `?` matching, ignoring case.
pub fn matches(pat: &[u8], name: &[u8]) -> bool {
    match (pat.first(), name.first()) {
        (None, None) => true,
        (Some(b'*'), _) => matches(&pat[1..], name) || (!name.is_empty() && matches(pat, &name[1..])),
        (Some(b'?'), Some(_)) => matches(&pat[1..], &name[1..]),
        (Some(a), Some(b)) => a.eq_ignore_ascii_case(b) && matches(&pat[1..], &name[1..]),
        _ => false,
    }
}
/// What is directly in a folder.
pub fn list(folder: &str) -> Vec<Found> {
    let prefix = format!("{}/", folder.to_ascii_lowercase());
    let mut at = prefix.clone();
    let mut out = Vec::new();
    while let Ok(i) = files::next(&at) {
        let path = files::path(&i).to_string();
        at = path.to_ascii_lowercase();
        if !at.starts_with(&prefix) {
            break;
        }
        if !at[prefix.len()..].contains('/') {
            out.push(Found { name: path[prefix.len()..].into(), info: i });
        }
    }
    out
}
pub fn find(pattern: &str) -> Result<Vec<Found>, u32> {
    let p = pattern.replace('\\', "/");
    let (dir, pat) = p.rsplit_once('/').map_or((".", p.as_str()), |(d, n)| (if d.is_empty() { "/" } else { d }, n));
    let dir = if dir.ends_with(':') { format!("{dir}/") } else { dir.to_string() };
    let dir = native(&dir).ok_or(3u32)?;
    let wild = pat.contains(['*', '?']);
    if !files::stat(&dir).is_ok_and(|i| files::is_folder(&i)) {
        return Err(3);
    }
    let pat = if pat == "*.*" { "*" } else { pat };
    let mut v = Vec::new();
    if wild && dir.contains('/') {
        for n in [".", ".."] {
            if let (true, Ok(info)) = (matches(pat.as_bytes(), n.as_bytes()), files::stat(&dir)) {
                v.push(Found { name: n.into(), info });
            }
        }
    }
    v.extend(list(&dir).into_iter().filter(|f| matches(pat.as_bytes(), f.name.as_bytes())));
    if v.is_empty() {
        Err(2)
    } else {
        Ok(v)
    }
}
/// Fill in a WIN32_FIND_DATA.
pub unsafe fn put_found(f: &Found, out: usize, wide: bool) {
    core::ptr::write_bytes(out as *mut u8, 0, if wide { 592 } else { 320 });
    put(out, 0, attributes(&f.info));
    for o in [4, 12, 20] {
        put(out, o, filetime(f.info.time));
    }
    put(out, 28, (f.info.size >> 32) as u32);
    put(out, 32, f.info.size as u32);
    if wide {
        cut_w(&f.name, (out + 44) as *mut u16, 260);
    } else {
        cut_a(&f.name, (out + 44) as *mut u8, 260);
    }
}

/// Calendar fields from seconds since 1970: year, month 1-12, day, hour,
/// minute, second, weekday (0 = Sunday), day of the year from 0.
pub fn civil(t: i64) -> [i32; 8] {
    let days = t.div_euclid(86400);
    let secs = t.rem_euclid(86400);
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + i64::from(m <= 2);
    let yday = days - days_from(y, 1, 1);
    [y as i32, m as i32, d as i32, (secs / 3600) as i32, (secs / 60 % 60) as i32, (secs % 60) as i32, (days + 4).rem_euclid(7) as i32, yday as i32]
}
pub fn days_from(y: i64, m: i64, d: i64) -> i64 {
    let y = y - i64::from(m <= 2);
    let era = y.div_euclid(400);
    let yoe = y.rem_euclid(400);
    let doy = (153 * ((m + 9) % 12) + 2) / 5 + d - 1;
    era * 146_097 + yoe * 365 + yoe / 4 - yoe / 100 + doy - 719_468
}
