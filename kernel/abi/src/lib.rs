//! The contract between the Reimei kernel and games: address-space layout,
//! system call numbers, and the page both sides share.
#![no_std]

use core::sync::atomic::{AtomicI32, AtomicU32, AtomicU64};

pub const ABI_VERSION: u32 = 1;

// Everything a game can touch lives in [USER_BASE, USER_END). The kernel owns
// the addresses below USER_BASE (physical memory, mapped one to one).
pub const USER_BASE: u64 = 0x4000_0000_0000;
pub const IMAGE_VA: u64 = USER_BASE;
pub const STACKS_VA: u64 = 0x4100_0000_0000;
pub const SHARED_VA: u64 = 0x4200_0000_0000;
pub const DISPLAY_VA: u64 = 0x4300_0000_0000;
pub const HEAP_VA: u64 = 0x4400_0000_0000;
/// Memory a program maps itself, at addresses it picks (`sys::MEM_MAP`).
pub const MAP_VA: u64 = 0x5000_0000_0000;
pub const USER_END: u64 = 0x7000_0000_0000;

/// Each thread gets a 2 MiB slot; only the top STACK_SIZE bytes are mapped, so
/// running off the end faults instead of corrupting a neighbour.
pub const STACK_SLOT: u64 = 2 << 20;
pub const STACK_SIZE: u64 = 256 << 10;
pub const MAX_THREADS: usize = 64;

pub mod sys {
    pub const NOP: u64 = 0;
    pub const EXIT: u64 = 1;
    pub const LOG: u64 = 2;
    pub const THREAD_SPAWN: u64 = 3;
    pub const THREAD_EXIT: u64 = 4;
    pub const WAIT: u64 = 5;
    pub const WAKE: u64 = 6;
    pub const SLEEP_UNTIL: u64 = 7;
    pub const PRESENT: u64 = 8;
    pub const MEM_GROW: u64 = 9;
    pub const LAUNCH: u64 = 10;
    pub const CORE_ID: u64 = 11;
    /// (address, bytes, protection): put zeroed memory there. Pages that are
    /// already mapped keep their content and get the new protection.
    pub const MEM_MAP: u64 = 13;
    pub const MEM_PROTECT: u64 = 14;
    pub const MEM_UNMAP: u64 = 15;
    /// Base address of the GS segment for this thread.
    pub const SET_GS: u64 = 16;
    /// A function to run in the faulting thread instead of ending the program.
    /// It gets a pointer to a `FaultFrame` and must not return.
    pub const FAULT_HANDLER: u64 = 17;
    /// (path, length, FILE_* flags) -> file number
    pub const FILE_OPEN: u64 = 18;
    /// (file, offset, buffer, length) -> bytes read
    pub const FILE_READ: u64 = 19;
    pub const FILE_WRITE: u64 = 20;
    pub const FILE_RESIZE: u64 = 21;
    /// (path, length, &mut FileInfo)
    pub const FILE_STAT: u64 = 22;
    pub const FILE_STAT_ID: u64 = 23;
    /// (path, length, &mut FileInfo): the first path after this one, in order.
    pub const FILE_NEXT: u64 = 24;
    pub const FILE_REMOVE: u64 = 25;
    /// (old path, length, new path, length)
    pub const FILE_RENAME: u64 = 26;
    /// (file, seconds since 1970)
    pub const FILE_SET_TIME: u64 = 27;
    /// (path, length, arguments, length): replace this program with a Windows one.
    pub const RUN_WINDOWS: u64 = 28;
}

pub const OK: i64 = 0;
pub const ERR_INVALID: i64 = -1;
pub const ERR_AGAIN: i64 = -2;
pub const ERR_TIMEOUT: i64 = -3;
pub const ERR_NO_MEMORY: i64 = -4;
pub const ERR_DENIED: i64 = -5;
pub const ERR_NOT_FOUND: i64 = -6;
pub const ERR_EXISTS: i64 = -7;
pub const ERR_NO_FOLDER: i64 = -8;

pub const PROT_READ: u64 = 1;
pub const PROT_WRITE: u64 = 2;
pub const PROT_EXEC: u64 = 4;

// Files live in memory until the PC is switched off. Paths use '/', upper and
// lower case are the same file, and the first part is the drive: "d" is what
// was in \REIMEI\APPS on the boot disk, "c" is where programs are installed.
pub const FILE_CREATE: u64 = 1;
pub const FILE_TRUNCATE: u64 = 2;
pub const FILE_FOLDER: u64 = 4;
pub const FILE_NEW: u64 = 8;
pub const PATH_MAX: usize = 400;
pub const INFO_FOLDER: u32 = 1;
pub const INFO_BOOT: u32 = 2;
#[repr(C)]
#[derive(Clone, Copy)]
pub struct FileInfo {
    pub id: u32,
    pub flags: u32,
    pub size: u64,
    pub time: u64,
    pub path_len: u32,
    pub pad: u32,
    pub path: [u8; PATH_MAX],
}
/// Processor state at a fault, in the order the kernel's entry code saves it.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct FaultFrame {
    /// r15 r14 r13 r12 r11 r10 r9 r8 rdi rsi rbp rbx rdx rcx rax
    pub regs: [u64; 15],
    pub vector: u64,
    pub err: u64,
    pub rip: u64,
    pub cs: u64,
    pub rflags: u64,
    pub rsp: u64,
    pub ss: u64,
    pub address: u64,
}
pub const ARGS_MAX: usize = 1024;

pub const BUFFERS: usize = 3;
pub const BUF_FREE: u32 = 0;
pub const BUF_QUEUED: u32 = 1;

pub const MAX_APPS: usize = 16;
pub const EVENTS: usize = 256;

pub const EV_KEY: u16 = 1; // code = key, value = 1 down / 0 up
pub const EV_MOUSE: u16 = 2; // value = dx, value2 = dy
pub const EV_BUTTON: u16 = 3; // code = button, value = 1 / 0
pub const EV_WHEEL: u16 = 4;

/// One input event, stamped with the CPU clock inside the interrupt handler.
#[repr(C)]
#[derive(Clone, Copy, Default, Debug)]
pub struct InputEvent {
    pub tsc: u64,
    pub kind: u16,
    pub code: u16,
    pub value: i16,
    pub value2: i16,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct AppInfo {
    pub name: [u8; 32],
}

pub const MAX_PCI: usize = 48;
/// One device found on the PCI bus, for the system page of the home screen.
#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct PciDev {
    pub vendor: u16,
    pub device: u16,
    pub class: u8,
    pub subclass: u8,
    pub bus: u8,
    pub devfn: u8,
}

/// Written by the kernel, mapped read-only into the running game. Reading the
/// clock, the input state or the display state therefore costs no system call.
#[repr(C)]
pub struct Shared {
    pub abi: u32,
    /// Index of the running program in `apps`.
    pub app: u32,
    pub tsc_hz: u64,
    /// Size of the buffers a game draws into.
    pub width: u32,
    pub height: u32,
    /// Distance between the starts of two buffers, in bytes.
    pub buffer_stride: u64,
    /// The real screen; the kernel scales up by `scale` when presenting.
    pub screen_width: u32,
    pub screen_height: u32,
    pub scale: u32,
    pub cores: u32,
    /// Cores reserved for the game.
    pub game_cores: u32,
    pub app_count: u32,
    pub mem_total: u64,
    pub mem_free: AtomicU64,
    pub cpu_name: [u8; 48],
    pub apps: [AppInfo; MAX_APPS],
    pub pci_count: u32,
    pub pci: [PciDev; MAX_PCI],

    pub keys: [AtomicU32; 8],
    pub mouse_x: AtomicI32,
    pub mouse_y: AtomicI32,
    pub buttons: AtomicU32,
    /// Number of events ever written; the newest is at (input_seq - 1) % EVENTS.
    pub input_seq: AtomicU32,
    pub events: [InputEvent; EVENTS],

    pub buf_state: [AtomicU32; BUFFERS],
    /// Goes up by one each time a buffer has reached the screen.
    pub shown: AtomicU32,
    /// Buffers replaced by a newer one before they were shown.
    pub dropped: AtomicU32,
    pub last_shown_tsc: AtomicU64,
    /// Time from `present` to the last pixel written, for the last buffer.
    pub last_present_cycles: AtomicU64,

    /// Date and time when the clock counter stood at `boot_tsc`.
    pub boot_unix: u64,
    pub boot_tsc: u64,
    /// What to run: path, a zero byte, arguments.
    pub args_len: u32,
    pub args: [u8; ARGS_MAX],
}

pub const SHARED_PAGES: usize = 2;
const _: () = assert!(core::mem::size_of::<Shared>() <= SHARED_PAGES * 4096);

/// Keys use PC "set 1" scan codes; extended keys have 0x80 added.
pub mod key {
    pub const ESC: u8 = 0x01;
    pub const TAB: u8 = 0x0F;
    pub const ENTER: u8 = 0x1C;
    pub const SPACE: u8 = 0x39;
    pub const W: u8 = 0x11;
    pub const A: u8 = 0x1E;
    pub const S: u8 = 0x1F;
    pub const D: u8 = 0x20;
    pub const P: u8 = 0x19;
    pub const LSHIFT: u8 = 0x2A;
    pub const F12: u8 = 0x58;
    pub const UP: u8 = 0xC8;
    pub const DOWN: u8 = 0xD0;
    pub const LEFT: u8 = 0xCB;
    pub const RIGHT: u8 = 0xCD;
}
