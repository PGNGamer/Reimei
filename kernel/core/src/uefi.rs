//! The small part of UEFI the kernel needs: screen, program files, memory map.
//! Reimei is itself a UEFI program, so there is no separate boot loader.
use core::ffi::c_void;
use core::ptr;

type Status = usize;
type Handle = *mut c_void;

#[repr(C)]
#[derive(Clone, Copy, PartialEq)]
struct Guid(u32, u16, u16, [u8; 8]);
const GOP: Guid = Guid(0x9042a9de, 0x23dc, 0x4a38, [0x96, 0xfb, 0x7a, 0xde, 0xd0, 0x80, 0x51, 0x6a]);
const LOADED_IMAGE: Guid = Guid(0x5b1b31a1, 0x9562, 0x11d2, [0x8e, 0x3f, 0x00, 0xa0, 0xc9, 0x69, 0x72, 0x3b]);
const FILE_SYSTEM: Guid = Guid(0x964e5b22, 0x6459, 0x11d2, [0x8e, 0x39, 0x00, 0xa0, 0xc9, 0x69, 0x72, 0x3b]);
const ACPI2: Guid = Guid(0x8868e871, 0xe4f1, 0x11d3, [0xbc, 0x22, 0x00, 0x80, 0xc7, 0x3c, 0x88, 0x81]);

#[repr(C)]
pub struct SystemTable {
    hdr: [u64; 3],
    vendor: *const u16,
    revision: u32,
    con: [usize; 6],
    runtime: usize,
    boot: *const BootServices,
    table_count: usize,
    tables: *const ConfigTable,
}
#[repr(C)]
struct ConfigTable {
    guid: Guid,
    table: *const u8,
}
#[repr(C)]
struct BootServices {
    hdr: [u64; 3],
    tpl: [usize; 2],
    allocate_pages: extern "efiapi" fn(u32, u32, usize, *mut u64) -> Status,
    free_pages: usize,
    get_memory_map: extern "efiapi" fn(*mut usize, *mut u8, *mut usize, *mut usize, *mut u32) -> Status,
    a: [usize; 11],
    handle_protocol: extern "efiapi" fn(Handle, *const Guid, *mut *mut c_void) -> Status,
    b: [usize; 9],
    exit_boot_services: extern "efiapi" fn(Handle, usize) -> Status,
    next_count: usize,
    stall: extern "efiapi" fn(usize) -> Status,
    set_watchdog: extern "efiapi" fn(usize, u64, usize, *const u16) -> Status,
    c: [usize; 7],
    locate_protocol: extern "efiapi" fn(*const Guid, *const c_void, *mut *mut c_void) -> Status,
}
#[repr(C)]
struct LoadedImage {
    a: [usize; 3],
    device: Handle,
    b: [usize; 4],
    base: u64,
    size: u64,
}
#[repr(C)]
struct Gop {
    fns: [usize; 3],
    mode: *const GopMode,
}
#[repr(C)]
struct GopMode {
    max: u32,
    mode: u32,
    info: *const GopInfo,
    info_size: usize,
    base: u64,
    size: usize,
}
#[repr(C)]
struct GopInfo {
    version: u32,
    width: u32,
    height: u32,
    format: u32,
    masks: [u32; 4],
    stride: u32,
}
#[repr(C)]
struct FileSystem {
    revision: u64,
    open_volume: extern "efiapi" fn(*mut FileSystem, *mut *mut File) -> Status,
}
#[repr(C)]
struct File {
    revision: u64,
    open: extern "efiapi" fn(*mut File, *mut *mut File, *const u16, u64, u64) -> Status,
    close: extern "efiapi" fn(*mut File) -> Status,
    delete: usize,
    read: extern "efiapi" fn(*mut File, *mut usize, *mut u8) -> Status,
}

#[derive(Clone, Copy)]
pub struct BootFile {
    /// "d/" and the path below \REIMEI\APPS, or "c/" and below \REIMEI\C.
    pub path: &'static str,
    /// None for a folder.
    pub data: Option<&'static [u8]>,
}
#[derive(Clone, Copy, Default, Debug)]
pub struct Screen {
    pub base: u64,
    pub size: usize,
    pub width: usize,
    pub height: usize,
    pub stride: usize,
    /// Red and blue are swapped compared with what games draw.
    pub swap_rb: bool,
}
#[derive(Clone, Copy)]
#[repr(C)]
pub struct MemRegion {
    pub kind: u32,
    pub start: u64,
    pub pages: u64,
}
pub const LOADER_MAX_REGIONS: usize = 512;
#[derive(Clone, Copy)]
pub struct BootInfo {
    pub screen: Option<Screen>,
    pub rsdp: u64,
    pub image: (u64, u64),
    pub files: &'static [BootFile],
    pub regions: &'static [MemRegion],
    /// Two pages below 1 MiB, for starting the other cores.
    pub low_pages: u64,
    /// Clock cycles in 20 ms by the firmware's own timer.
    pub tsc_20ms: u64,
}

const ANY_PAGES: u32 = 0;
const MAX_ADDRESS: u32 = 1;
const LOADER_DATA: u32 = 2;

fn alloc(bs: &BootServices, bytes: usize) -> *mut u8 {
    let mut addr = 0u64;
    let st = (bs.allocate_pages)(ANY_PAGES, LOADER_DATA, bytes.div_ceil(4096).max(1), &mut addr);
    assert!(st == 0, "firmware is out of memory");
    addr as *mut u8
}

const MAX_FILES: usize = 4096;
const NAMES: usize = 256 * 1024;

/// What was found on the boot disk, in plain memory: there is no heap yet.
struct Found {
    files: *mut BootFile,
    count: usize,
    names: *mut u8,
    used: usize,
}

/// Write a firmware (UTF-16) name as UTF-8. Returns its length, or None if it
/// does not fit.
unsafe fn utf8_name(name: *const u16, out: *mut u8, room: usize) -> Option<usize> {
    let mut len = 0;
    let units = (0..255).map(|i| *name.add(i)).take_while(|&c| c != 0);
    for c in char::decode_utf16(units) {
        let c = c.unwrap_or('_');
        let mut b = [0u8; 4];
        let n = c.encode_utf8(&mut b).len();
        if len + n > room {
            return None;
        }
        ptr::copy_nonoverlapping(b.as_ptr(), out.add(len), n);
        len += n;
    }
    Some(len)
}

/// Read a folder and everything below it into memory.
unsafe fn load_dir(bs: &BootServices, dir: *mut File, prefix: &str, depth: u32, out: &mut Found) {
    let mut info = [0u64; 128];
    while out.count < MAX_FILES - 1 {
        let mut len = core::mem::size_of_val(&info);
        if ((*dir).read)(dir, &mut len, info.as_mut_ptr() as *mut u8) != 0 || len == 0 {
            break;
        }
        let size = info[1] as usize;
        let folder = info[9] & 0x10 != 0;
        let wname = (info.as_ptr() as *const u16).add(40);
        if *wname == b'.' as u16 {
            continue; // ".", "..", and hidden files other systems leave behind
        }
        let start = out.names.add(out.used);
        let sep = usize::from(!prefix.is_empty());
        let room = NAMES - out.used;
        if room < prefix.len() + sep {
            break;
        }
        ptr::copy_nonoverlapping(prefix.as_ptr(), start, prefix.len());
        if sep == 1 {
            *start.add(prefix.len()) = b'/';
        }
        let at = prefix.len() + sep;
        let Some(n) = utf8_name(wname, start.add(at), room - at) else { break };
        if at + n > reimei_abi::PATH_MAX - 2 {
            continue;
        }
        let path = core::str::from_utf8_unchecked(core::slice::from_raw_parts(start, at + n));
        let mut file = ptr::null_mut::<File>();
        if ((*dir).open)(dir, &mut file, wname, 1, 0) != 0 {
            continue;
        }
        let mut data = None;
        if !folder {
            let buf = alloc(bs, size);
            let mut got = size;
            let st = ((*file).read)(file, &mut got, buf);
            if st != 0 || got != size {
                ((*file).close)(file);
                continue;
            }
            data = Some(core::slice::from_raw_parts(buf, size));
        }
        out.used += at + n;
        out.files.add(out.count).write(BootFile { path, data });
        out.count += 1;
        if folder && depth < 8 {
            load_dir(bs, file, path, depth + 1, out);
        }
        ((*file).close)(file);
    }
}

/// Read the programs and the installed files into memory.
unsafe fn load_files(bs: &BootServices, device: Handle) -> &'static [BootFile] {
    let mut fs: *mut c_void = ptr::null_mut();
    if (bs.handle_protocol)(device, &FILE_SYSTEM, &mut fs) != 0 {
        return &[];
    }
    let (mut root, mut dir) = (ptr::null_mut::<File>(), ptr::null_mut::<File>());
    let fs = fs as *mut FileSystem;
    if ((*fs).open_volume)(fs, &mut root) != 0 {
        return &[];
    }
    let files = alloc(bs, MAX_FILES * core::mem::size_of::<BootFile>()) as *mut BootFile;
    let mut found = Found { files, count: 0, names: alloc(bs, NAMES), used: 0 };
    for (drive, folder) in [("c", "\\REIMEI\\C"), ("d", "\\REIMEI\\APPS")] {
        files.add(found.count).write(BootFile { path: drive, data: None });
        found.count += 1;
        let mut path = [0u16; 16];
        for (d, s) in path.iter_mut().zip(folder.bytes()) {
            *d = s as u16;
        }
        if ((*root).open)(root, &mut dir, path.as_ptr(), 1, 0) == 0 {
            load_dir(bs, dir, drive, 0, &mut found);
        }
    }
    let all = core::slice::from_raw_parts_mut(files, found.count);
    // Firmware returns files in disk order; keep the menu stable.
    all.sort_unstable_by_key(|f| f.path);
    all
}

/// Collect what the kernel needs, then end the firmware's control of the machine.
pub unsafe fn take_over(image: Handle, st: *const SystemTable) -> BootInfo {
    let st = &*st;
    let bs = &*st.boot;
    (bs.set_watchdog)(0, 0, 0, ptr::null());

    let mut p: *mut c_void = ptr::null_mut();
    let mut screen = None;
    if (bs.locate_protocol)(&GOP, ptr::null(), &mut p) == 0 {
        let m = &*(*(p as *const Gop)).mode;
        let i = &*m.info;
        if i.format <= 1 {
            screen = Some(Screen {
                base: m.base,
                size: m.size,
                width: i.width as usize,
                height: i.height as usize,
                stride: i.stride as usize,
                swap_rb: i.format == 0,
            });
        }
    }
    assert!((bs.handle_protocol)(image, &LOADED_IMAGE, &mut p) == 0);
    let li = &*(p as *const LoadedImage);
    let files = load_files(bs, li.device);

    let mut rsdp = 0;
    for i in 0..st.table_count {
        let t = &*st.tables.add(i);
        if t.guid == ACPI2 {
            rsdp = t.table as u64;
        }
    }
    let mut low_pages = 0xF_FFFFu64;
    if (bs.allocate_pages)(MAX_ADDRESS, LOADER_DATA, 2, &mut low_pages) != 0 {
        low_pages = 0; // single-core start
    }
    let t0 = crate::cpu::rdtsc();
    (bs.stall)(20_000);
    let tsc_20ms = crate::cpu::rdtsc() - t0;

    let cap = 128 * 1024;
    let map = alloc(bs, cap);
    let regions = alloc(bs, LOADER_MAX_REGIONS * core::mem::size_of::<MemRegion>()) as *mut MemRegion;
    let (mut len, mut key, mut dsize, mut ver) = (0usize, 0usize, 0usize, 0u32);
    let mut ok = false;
    for _ in 0..8 {
        len = cap;
        if (bs.get_memory_map)(&mut len, map, &mut key, &mut dsize, &mut ver) == 0
            && (bs.exit_boot_services)(image, key) == 0
        {
            ok = true;
            break;
        }
    }
    assert!(ok, "firmware would not hand over");
    core::arch::asm!("cli");
    let n = (len / dsize).min(LOADER_MAX_REGIONS);
    for i in 0..n {
        let d = map.add(i * dsize);
        regions.add(i).write(MemRegion {
            kind: *(d as *const u32),
            start: *(d.add(8) as *const u64),
            pages: *(d.add(24) as *const u64),
        });
    }
    BootInfo {
        screen,
        rsdp,
        image: (li.base, li.size),
        files,
        regions: core::slice::from_raw_parts(regions, n),
        low_pages,
        tsc_20ms,
    }
}
