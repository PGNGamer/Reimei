//! Reimei kernel.
//!
//! Written from scratch in Rust with no outside code. The kernel file is itself
//! a UEFI program: the PC's firmware starts it directly, it collects what it
//! needs from the firmware, then takes over the machine.
#![no_std]
#![no_main]
#![allow(clippy::missing_safety_doc, clippy::not_unsafe_ptr_arg_deref)]

extern crate alloc;

mod apic;
mod arch;
mod cpu;
mod display;
mod files;
mod input;
mod mem;
mod paging;
mod pci;
mod sched;
mod serial;
mod smp;
mod sync;
mod uefi;
mod usb;
mod user;

use core::arch::asm;
use core::sync::atomic::Ordering::SeqCst;
use reimei_abi::{PciDev, ABI_VERSION, MAX_APPS, MAX_PCI};

static BOOT: sync::Global<uefi::BootInfo> = sync::Global::new();

#[no_mangle]
pub extern "efiapi" fn efi_main(image: *mut core::ffi::c_void, st: *const uefi::SystemTable) -> usize {
    unsafe {
        serial::init();
        BOOT.set(uefi::take_over(image, st));
        let info = BOOT.get();
        cpu::TSC_HZ.store(info.tsc_20ms * 50, SeqCst);
        log!("Reimei kernel {} starting", env!("CARGO_PKG_VERSION"));
        let plan = display::plan(&info.screen);
        let buffers = mem::init(info.regions, plan.stride * reimei_abi::BUFFERS as u64);
        cpu::init_early();
        paging::init(info);
        asm!("mov cr3, {}", in(reg) paging::kernel_root());
        cpu::init_features();
        // Leave the firmware's stack for one of our own.
        let stack = alloc::alloc::alloc(core::alloc::Layout::from_size_align_unchecked(sched::KSTACK, 16));
        let top = stack as u64 + sched::KSTACK as u64;
        asm!("mov rsp, {top}", "call {main}", top = in(reg) top, main = sym kmain,
            in("rdi") buffers, in("rsi") top, options(noreturn));
    }
}

/// List the devices in the PC. Nothing is driven yet; the list is shown on the
/// home screen so that it can be read off a real machine.
unsafe fn pci_scan(out: &mut [PciDev; MAX_PCI]) -> u32 {
    let mut n = 0;
    for bus in 0..256 {
        for devfn in 0..256 {
            if devfn & 7 != 0 && pci::read(bus, devfn & !7, 0x0C) >> 16 & 0x80 == 0 {
                continue;
            }
            let id = pci::read(bus, devfn, 0);
            if id & 0xFFFF == 0xFFFF || n == MAX_PCI {
                continue;
            }
            let class = pci::read(bus, devfn, 8);
            out[n] = PciDev {
                vendor: id as u16,
                device: (id >> 16) as u16,
                class: (class >> 24) as u8,
                subclass: (class >> 16) as u8,
                bus: bus as u8,
                devfn: devfn as u8,
            };
            n += 1;
        }
    }
    n as u32
}

extern "sysv64" fn kmain(buffers: u64, stack_top: u64) -> ! {
    unsafe {
        let info = BOOT.get();
        arch::init_idt();
        let cpu0 = sched::new_cpu(0, stack_top);
        arch::init_cpu(cpu0);
        mem::reclaim_firmware(info.regions);
        let acpi = apic::parse(info.rsdp);
        apic::init();
        apic::init_cpu();
        apic::calibrate();
        (*cpu0).apic_id = apic::id();
        (*cpu0).online.store(true, SeqCst);
        if acpi.ioapic != 0 {
            paging::map_device(acpi.ioapic, 4096, paging::UC);
            apic::mask_all(&acpi);
            apic::route(&acpi, acpi.irq1, arch::V_KBD, (*cpu0).apic_id);
            apic::route(&acpi, acpi.irq12, arch::V_MOUSE, (*cpu0).apic_id);
        } else {
            log!("no I/O interrupt controller found: keyboard and mouse will not work");
        }
        let plan = display::plan(&info.screen);
        display::init(info.screen, plan, buffers);
        usb::find((*cpu0).apic_id);
        smp::start(&acpi, info.low_pages);
        input::init();

        // Programs found on the boot disk.
        files::init(info.files);
        let mut apps =
            user::Apps { files: [None; MAX_APPS], count: 0, home: usize::MAX, autorun: None, windows: None };
        let s = &mut *display::shared_ptr();
        let mut first = None;
        for f in info.files {
            let Some((stem, kind)) = f.path.strip_prefix("d/").and_then(|p| p.rsplit_once('.')) else { continue };
            if f.data.is_none() || stem.contains('/') {
                continue;
            }
            if stem.eq_ignore_ascii_case("autorun") && (kind.eq_ignore_ascii_case("exe") || kind.eq_ignore_ascii_case("msi")) {
                first = Some(f.path);
            }
            if !kind.eq_ignore_ascii_case("elf") || stem.len() > 31 || apps.count == MAX_APPS {
                continue;
            }
            let i = apps.count;
            s.apps[i].name[..stem.len()].copy_from_slice(stem.as_bytes());
            s.apps[i].name.make_ascii_lowercase();
            match &s.apps[i].name[..stem.len()] {
                b"home" => apps.home = i,
                b"autorun" => apps.autorun = Some(i),
                b"windows" => apps.windows = Some(i),
                _ => {}
            }
            apps.files[i] = Some(*f);
            apps.count = i + 1;
        }
        if let (None, Some(path), Some(w)) = (apps.autorun, first, apps.windows) {
            apps.autorun = Some(w);
            let mut a = user::ARGS.lock();
            a.0[..path.len()].copy_from_slice(path.as_bytes());
            a.1 = path.len() + 1;
        }
        assert!(apps.home != usize::MAX, "no home screen on the boot disk (\\REIMEI\\APPS\\HOME.ELF)");
        s.abi = ABI_VERSION;
        s.tsc_hz = cpu::TSC_HZ.load(SeqCst);
        s.width = plan.w as u32;
        s.height = plan.h as u32;
        s.buffer_stride = plan.stride;
        s.screen_width = info.screen.map_or(0, |s| s.width as u32);
        s.screen_height = info.screen.map_or(0, |s| s.height as u32);
        s.scale = plan.scale as u32;
        s.cores = sched::ncpu();
        s.game_cores = (sched::ncpu() - 1).max(1);
        s.app_count = apps.count as u32;
        s.cpu_name = cpu::name();
        s.boot_tsc = cpu::rdtsc();
        s.boot_unix = cpu::date();
        s.pci_count = pci_scan(&mut s.pci);
        let frames = mem::FRAMES.lock();
        s.mem_total = frames.total;
        s.mem_free.store(frames.free, SeqCst);
        drop(frames);
        user::APPS.set(apps);

        log!(
            "{} cores, {} MiB memory, clock {} MHz, screen {}x{} drawn at {}x{}, {} programs, {} devices",
            s.cores, s.mem_total >> 20, s.tsc_hz / 1_000_000, s.screen_width, s.screen_height, s.width, s.height,
            s.app_count, s.pci_count
        );
        if info.screen.is_none() {
            log!("the firmware gave no screen: running without a picture");
        }
        for d in &s.pci[..s.pci_count as usize] {
            log!("device {:02x}:{:02x}.{} {:04x}:{:04x} class {:02x}{:02x}",
                d.bus, d.devfn >> 3, d.devfn & 7, d.vendor, d.device, d.class, d.subclass);
        }
        user::boot_request();
        display::PRESENTER.store(sched::spawn_kernel(0, display::presenter), SeqCst);
        user::SUPERVISOR.store(sched::spawn_kernel(0, user::supervisor), SeqCst);
        usb::start();
        sched::idle()
    }
}

#[panic_handler]
fn panic(info: &core::panic::PanicInfo) -> ! {
    unsafe {
        asm!("cli");
        if !sched::PANICKED.swap(true, SeqCst) {
            serial::write_unlocked(format_args!("REIMEI-PANIC {}\n", info));
            display::panic_screen(format_args!("{}", info));
        }
        loop {
            asm!("hlt");
        }
    }
}
