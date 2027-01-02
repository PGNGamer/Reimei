# The kernel in Reimei

Reimei runs **Bazzite's gaming kernel, unchanged**, and adds its own settings on top of it. Nothing is compiled. This page says what that kernel already does for games, what Reimei adds, what was left out and why.

Run `reimei-gaming-status` in a terminal to see what is active on a PC.

## What Bazzite's kernel already does

Bazzite's kernel is the [Open Gaming Collective](https://github.com/OpenGamingCollective/linux) kernel: Fedora's kernel with about 300 extra changes. Checked against its source and build settings on 2 January 2027 (version 7.3.9):

| Already there | What it does |
|---|---|
| ntsync, loaded at start-up | Windows games' threads wait and wake the way they do on Windows. Proton uses it by itself. |
| 1000 Hz timer | The kernel looks at what should run 1000 times a second. |
| Switchable task switching (`PREEMPT_DYNAMIC`) | Lets the setting in "What Reimei adds" be chosen at start-up. |
| Replaceable scheduler (sched_ext) | Lets a game scheduler be loaded while the PC runs. Bazzite installs the schedulers but leaves them off on desktops. |
| HDR and variable refresh rate work that is not in Linux yet | Mostly for AMD and Intel graphics over HDMI. |
| Drivers for handhelds, controllers and wheels | Steam Deck, ROG Ally, Legion Go, Xbox controllers and others. |
| `vm.max_map_count` raised, split-lock slowdown off | Some Windows games crash or crawl without these. |
| Compressed swap in memory (zram), a disk scheduler per drive type, multi-generation memory lists | Keeps the PC responsive when memory or the drive is busy. |
| NVIDIA's driver built for exactly this kernel, signed | In the two NVIDIA images. |

The extra changes are almost all hardware support and display features. None of them changes how fast the kernel itself runs: it has Fedora's standard scheduler and Fedora's compiler settings.

## What Reimei adds

None of this has been measured on a real PC yet. Where a gain is expected it is in smoothness (fewer dips and hitches when the processor is busy), not in average frame rate.

| Setting | File | What to expect |
|---|---|---|
| **Game scheduler**: `scx_lavd`, the scheduler written for the Steam Deck, runs from start-up. It gives the processor first to what must answer quickly (the game, sound, the desktop). | `/etc/scx_loader.toml`, and `scx_loader.service` is switched on in `build_files/build.sh` | The setting most likely to be felt, above all on a processor with few cores while something else is running (a download, shaders being built). The desktop's power setting picks its mode: Balanced, Performance (gaming mode) or Power Saver. |
| **Instant task switching**: `preempt=full` | `/usr/lib/bootc/kargs.d/20-reimei-gaming.toml` | A thread that wakes up runs at once instead of waiting for the next timer tick, at most 1 ms sooner. Lower reaction time, no higher frame rate. Arch Linux and CachyOS use this by default. |
| **Swap tuned for compressed memory** | `/usr/lib/sysctl.d/72-reimei-memory.conf` | Only matters when memory is nearly full. The values Bazzite uses on the Steam Deck. |
| **Freeze protection**: what ran in the last second stays in memory | `/usr/lib/tmpfiles.d/reimei-gaming.conf` | Only matters when memory runs out: one program is stopped instead of the whole PC freezing. |

The image build checks that the kernel still has the feature each setting needs. If Bazzite ever drops one, the build shows a warning and leaves that setting out instead of failing, so security updates keep arriving.

### Switching the game scheduler off

If the scheduler stops or hangs, the kernel goes back to its normal one by itself. To turn it off for good on one PC:

```
sudo systemctl disable --now scx_loader.service
```

To turn it off for everyone, remove the `systemctl enable scx_loader.service` line in section 14 of `build_files/build.sh`.

## What was left out, and why

| Idea | Why not |
|---|---|
| **Compiling Reimei's own kernel** | What a self-built "gaming kernel" changes is the scheduler, task switching, the timer and compiler settings. The first three are covered above without compiling. Reimei would have to rebuild and sign the NVIDIA driver and every other module for its own kernel on each update, PCs with Secure Boot on would need a new key enrolled by hand, and a failed build would hold back security fixes. That is a lot of ways to break Steam and the graphics drivers for a difference nobody has shown to be visible in games. |
| Compiler settings for newer processors (x86-64-v3) | Such a kernel does not start on processors without AVX2, which includes the 3rd generation Intel Core i3 in the test PC. |
| `mitigations=off` | Turns off the protections against Spectre, Meltdown and similar attacks. It is the one kernel option with a clear speed-up on old Intel processors, and it makes the PC easier to attack from a web page. Not a default; a choice for the owner of each PC. |
| Large memory pages always on | Bazzite's setting (only for programs that ask) is the one Valve uses on the Steam Deck. "Always" helps some games and causes hitches in others. |
| Kernel watchdogs off, other small `sysctl` tweaks | No gain that can be measured on a desktop. |
| Forcing the processor to full speed | Left to the desktop's power setting: choose Performance there. |
