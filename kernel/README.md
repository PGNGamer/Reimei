# Reimei kernel

A kernel written from scratch for one job: running a game. It is the start of the ground-up rebuild of Reimei. Everything in this folder is original Rust and assembly; no code from Linux or any other kernel or library is used, only Rust's own `core` and `alloc`.

> **Status: it boots and runs a game in an emulator. It has not been started on a real PC yet.** It cannot run Steam, Proton or existing PC games, and it has no graphics-card, disk or network drivers. The Bazzite-based Reimei in the rest of this repository is untouched and is still the system to install.

| Home screen | Daybreak |
|---|---|
| ![Home screen](docs/home.png) | ![Daybreak](docs/daybreak.png) |

Both pictures are from the emulator, at 1920x1080.

## What works today

- Starts directly from a PC's UEFI firmware (the kernel file is the boot file; there is no separate boot loader), takes over the machine and starts every processor core.
- Runs one program at a time in user mode, in its own address space: the home screen or a game. A program that crashes or attacks the kernel is stopped and the home screen comes back. F12 leaves any game.
- **Home**, a home screen that lists the games on the disk and shows what is in the PC.
- **Daybreak**, a small first-person game drawn by the CPU across all game cores.
- USB keyboards and mice plugged straight into the PC (xHCI controllers), including plugging and unplugging while it runs, and PS/2 keyboards and mice.
- Picture through the screen the firmware set up, so it needs no graphics driver. On screens wider than 1280 pixels, games are drawn at a half or a third of the size and scaled up; the home screen uses every pixel.
- **Reimei Sans**, the system font: an original typeface in two weights, in the plain, rounded style of modern phone and desktop interfaces. Programs draw it with smooth edges at any size (`sdk/src/font.rs`).
- Sound through the PC's own sound chip (Intel HD Audio: speaker, headphone and line-out jacks). A game writes sound straight into the memory the chip is playing, with no system call, so the delay is only the lead the game picks (Daybreak uses about 15 ms). The automatic test records what is played and checks it. Tested in the emulator only; no HDMI or DisplayPort sound, no volume control, no microphone.

## What makes it a gaming kernel

| Choice | Why |
|---|---|
| Core 0 is the system core; every other core belongs to the game | Device interrupts and the copy to the screen never interrupt game threads |
| No regular timer tick | A core running one thread is never interrupted by the kernel. The timer is set only when another thread is waiting for the core or a sleep is due, to the exact clock cycle where the processor allows it |
| Threads stay on their core | Warm caches, and the thread switch needs no locks between cores |
| Game memory and display buffers use 2 MiB pages | 512 times fewer address translations to miss than with 4 KiB pages |
| A status page shared read-only with the game | Reading the clock, the keyboard and mouse state and the display state costs no system call |
| Three display buffers, and `present` returns at once | The game never waits for the screen; a frame overtaken by a newer one is dropped, not shown late |
| Input is time-stamped inside the interrupt handler | A game can measure, and show, how old an input is when its frame reaches the screen |
| Vector registers are saved only when a thread is actually interrupted | Waiting, sleeping and waking cost a plain register switch |
| The screen memory is mapped write-combining | Whole frames are copied to it in bursts |

The kernel is about 3,600 lines: `core/src/sched.rs` (threads and scheduling), `user.rs` (programs and system calls), `arch.rs` (interrupt and system call entry), `paging.rs` and `mem.rs` (memory), `display.rs`, `input.rs`, `usb.rs`, `apic.rs` and `smp.rs` (interrupt controllers, other cores), `uefi.rs` (start-up). `abi/` is the contract between kernel and games, `sdk/` is what a game is written against, `apps/` holds the programs.

## Building and trying it

Needs Rust (rustup installs the right version from `rust-toolchain.toml`), `mtools` and `sfdisk`; QEMU and OVMF to run it.

```
./build.sh                      # -> out/reimei.img
./run.sh                        # opens it in a QEMU window
python3 tools/test.py selftest  # boots it and runs the self-test (also: crash, boot)
```

The **Build and boot-test the kernel** workflow does the same on every change under `kernel/`, and keeps the image and screenshots as an artifact.

`out/reimei.img` is a complete USB image. Written to a USB stick, it is meant to start on a UEFI PC with Secure Boot off. Starting it does not touch the PC's own drives: the kernel contains no code that can read or write a disk.

## Tested, and not

Tested in QEMU (software emulation, no hardware acceleration), by `tools/test.py`:

- the self-test program (`apps/selftest`): 21 checks covering system calls, memory, threads and locks, wake-ups between cores, sleep timing, threads sharing a core keeping their floating-point and 256-bit registers, frames, and a key press. Passes on 1, 2 and 4 cores, on an emulated Ivy Bridge processor (the test PC's generation: AVX, no AVX2), on the oldest 64-bit processor QEMU models, and on its newest; and with 2 GB and 10 GB of memory.
- a program that writes to kernel memory is stopped, and the home screen starts after it;
- the home screen, starting Daybreak, playing, and F12 back to the home screen, at 1280x800 and 1920x1080;
- all of that with only a USB keyboard and no PS/2 controller in the machine, on a USB controller with an interrupt and on one without, and with the keyboard pulled out and another plugged in.

Not tested or not there:

- **No real PC yet.** Timings measured in the emulator say nothing about real hardware, so none are quoted here.
- **USB input has only met emulated hardware.** Two parts exist for real PCs and cannot run in the emulator: taking the controller over from the firmware, and switching an Intel board's ports from the old controller to the new one. Keyboards and mice behind a USB hub, ones that do not offer the simple "boot" protocol, and PCs with only older USB controllers (EHCI, UHCI, OHCI) do not work.
- The code path for firmware that starts the interrupt controller in "x2APIC" mode has never run.
- No vertical sync: the firmware screen gives no signal for it, so frames can tear.
- No power-off or restart; hold the power button.
- Kernel stacks have no guard pages.

## Next

1. First start on the test PC from a USB stick.
2. Loading and saving files (sound is done).
3. A first real game as a program on top (a port of an open-source one).
4. A driver for the test PC's Radeon RX 550, so games are drawn by the graphics card.

## Files made by tools

`sdk/assets/sans-*.bin` is the system font, and `branding/fonts/` holds the same letters as ordinary TrueType files. `tools/make-font.py` draws both from code; no other font's outlines are used. It covers English letters, digits and punctuation (108 characters), not accented letters or Japanese yet.

`sdk/assets/font.bin`, used only by the kernel's error screen, is an 8x16 rendering of DejaVu Sans Mono Bold, and `sdk/assets/logo.bin` is the Reimei mark from `branding/mark.png`; `tools/make-assets.py` makes both.

Programs are built with Rust's ordinary x86-64 ELF settings (the `x86_64-unknown-linux-gnu` target) because that gives them hardware floating point on stable Rust. Nothing from Linux is linked in; the program file format is plain static ELF.
