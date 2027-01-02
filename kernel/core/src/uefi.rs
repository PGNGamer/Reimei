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
    pub name: [u8; 32],
    pub data: &'static [u8],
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
    pub files: [Option<BootFile>; 24],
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

/// Read every file in a folder into memory.
unsafe fn load_files(bs: &BootServices, device: Handle, out: &mut [Option<BootFile>]) {
    let mut fs: *mut c_void = ptr::null_mut();
    if (bs.handle_protocol)(device, &FILE_SYSTEM, &mut fs) != 0 {
        return;
    }
    let (mut root, mut dir) = (ptr::null_mut::<File>(), ptr::null_mut::<File>());
    let fs = fs as *mut FileSystem;
    if ((*fs).open_volume)(fs, &mut root) != 0 {
        return;
    }
    let mut path = [0u16; 16];
    for (d, s) in path.iter_mut().zip(b"\\REIMEI\\APPS".iter()) {
        *d = *s as u16;
    }
    if ((*root).open)(root, &mut dir, path.as_ptr(), 1, 0) != 0 {
        return;
    }
    let mut count = 0;
    let mut info = [0u64; 128];
    while count < out.len() {
        let mut len = core::mem::size_of_val(&info);
        if ((*dir).read)(dir, &mut len, info.as_mut_ptr() as *mut u8) != 0 || len == 0 {
            break;
        }
        let size = info[1] as usize;
        if info[9] & 0x10 != 0 || size == 0 {
            continue;
        }
        let wname = (info.as_ptr() as *const u16).add(40);
        let mut file = ptr::null_mut::<File>();
        if ((*dir).open)(dir, &mut file, wname, 1, 0) != 0 {
            continue;
        }
        let buf = alloc(bs, size);
        let mut got = size;
        let st = ((*file).read)(file, &mut got, buf);
        ((*file).close)(file);
        if st != 0 || got != size {
            continue;
        }
        let mut name = [0u8; 32];
        for (i, c) in name.iter_mut().take(31).enumerate() {
            let w = *wname.add(i);
            if w == 0 {
                break;
            }
            *c = if w < 128 { (w as u8).to_ascii_lowercase() } else { b'?' };
        }
        out[count] = Some(BootFile { name, data: core::slice::from_raw_parts(buf, size) });
        count += 1;
    }
    // Firmware returns files in disk order; keep the menu stable.
    out[..count].sort_unstable_by_key(|f| f.map(|f| f.name));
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
    let mut files = [None; 24];
    load_files(bs, li.device, &mut files);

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
