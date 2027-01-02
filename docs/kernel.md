# The kernel in Reimei

Reimei has its own kernel: **Fedora's kernel source, compiled by Reimei with a game scheduler added**. Nothing in it comes from Bazzite, the Open Gaming Collective or Universal Blue.

Run `reimei-gaming-status` in a terminal to see what is active on a PC.

## What it is made of

| Part | Where it comes from |
|---|---|
| The kernel source and its build recipe | Fedora's own kernel source package for the Fedora release Reimei is built on, downloaded from Fedora and checked against Fedora's signing key |
| The BORE scheduler | [firelzrd/bore-scheduler](https://github.com/firelzrd/bore-scheduler), its author's own repository. The patches are kept in `kernel/patches`. |
| ntsync, sched_ext, the 1000 Hz timer | Already part of Linux and of Fedora's kernel. Reimei only changes how ntsync is built. |

The result is Fedora's normal set of kernel packages with `.reimei` in the version, for example `7.3.9-300.reimei1.fc45.x86_64`.

## What Reimei changes

None of this has been measured on a real PC yet. Where a gain is expected it is in smoothness (fewer dips and hitches when the processor is busy), not in average frame rate.

| Change | Where | What to expect |
|---|---|---|
| **BORE scheduler.** Programs that run in short bursts (a game's frame and sound threads, the desktop) get the processor before programs that grind away in the background. | `kernel/patches`, `CONFIG_SCHED_BORE` in `kernel/reimei.config` | The change most likely to be felt, above all on a processor with few cores while something else is running (a download, shaders being built). |
| **Instant task switching** is the default (Fedora's default is "lazy"). | `CONFIG_PREEMPT` in `kernel/reimei.config` | A thread that wakes up runs at once instead of waiting for the next timer tick, at most 1 ms sooner. Lower reaction time, no higher frame rate. |
| **ntsync built in.** Windows games' threads wait and wake the way they do on Windows. Fedora builds it as a separate module that has to be loaded first. | `CONFIG_NTSYNC` in `kernel/reimei.config` | Proton uses it by itself when it is there. Helps games that juggle many threads. |
| **Limits Windows games run into**: more memory areas per program, no deliberate slowdown for "split locks". | `system_files/usr/lib/sysctl.d/70-reimei-gaming.conf` | Some Windows games crash or stutter badly without these. |
| **Swap tuned for compressed memory**, and no long freeze when memory runs out. | the same file, and `system_files/usr/lib/tmpfiles.d/reimei-gaming.conf` | Only matters when memory is nearly full. |

Everything else is Fedora's configuration, unchanged. BORE can be switched off on a running PC with `sudo sysctl kernel.sched_bore=0`, and task switching can be set back at start-up with the boot option `preempt=lazy`.

## How it is built

`.github/workflows/build-kernel.yml` runs every day and whenever something under `kernel/` changes:

1. **Compile** (`kernel/build-kernel.sh`, in a Fedora container). It downloads Fedora's current kernel source package, sets the build id `.reimei<N>` (`kernel/REVISION`), adds the BORE patch that fits that kernel version and Reimei's configuration, and builds with Fedora's own spec file. Before the long compile it checks that the patch fits and that Fedora's build accepted every line of `kernel/reimei.config`. A compile takes a few hours, so the packages are kept and reused until Fedora ships a new kernel or `kernel/` changes.
2. **Start it in a virtual PC** (`tests/boot-test.sh`). Plain Fedora with Reimei's kernel is installed onto a virtual drive and started. The test passes only if it reaches its running state with BORE and instant task switching active.
3. **NVIDIA check.** NVIDIA's driver from RPM Fusion is compiled against the new kernel, so a kernel that NVIDIA's driver does not build for is never published.
4. **Publish**, on the `main` branch only: the packages go to `ghcr.io/pgngamer/reimei-kernel:<Fedora release>`.

The image build then takes the packages from there and runs `build_files/kernel/install.sh`, which replaces Fedora's kernel with Reimei's. If no Reimei kernel is available the script changes nothing and the image keeps Fedora's kernel.

| To change | Edit |
|---|---|
| A kernel option | `kernel/reimei.config`, then raise the number in `kernel/REVISION` |
| The scheduler patch, or add one for a new kernel series | `kernel/patches` (see `kernel/README.md`), then raise `kernel/REVISION` |
| The Fedora release | `FEDORA_VERSION` in `.github/workflows/build-kernel.yml` |

## What has to be kept up

- **A new kernel series needs a new BORE patch.** When Fedora moves from, say, 7.3 to 7.4, the build stops with "No scheduler patch fits" until the matching patch from the BORE repository is added to `kernel/patches`. Until then the last published Reimei kernel stays in use.
- **Secure Boot.** The kernel is signed with Reimei's own key, which every PC that has Secure Boot on must enrol once. See below.
- **Drivers outside the kernel** (NVIDIA's) are compiled for Reimei's kernel during the image build. If that fails the image build fails, and PCs stay on the last good version.

## Secure Boot

A PC with Secure Boot on starts only a kernel signed with a key it trusts. Fedora's kernel has such a signature; one that Reimei compiles needs a signature of Reimei's own, and each PC has to be told once to trust it.

`kernel/sign-kernel.sh` does the signing, in a job of its own after the compile. It first removes whatever signature the packages came with: Fedora's build recipe, used outside Fedora, may sign with a public test certificate that no PC trusts.

| | Without the key | With the key |
|---|---|---|
| The published kernel | has no signature | is signed by Reimei |
| `/usr/share/reimei/kernel-signer` in the image | `none` | `reimei <SHA-256 of the certificate>` |
| A PC with Secure Boot on | does not start it | starts it once the certificate is enrolled |

The key pair:

- The **private half** is the Actions secret `REIMEI_SECURE_BOOT_KEY` of this repository. David made it and keeps the backup. It must never be put in the repository or sent to anyone: whoever has it can make a kernel that Reimei PCs trust.
- The **public half** is `kernel/secure-boot/reimei.pem`. It is valid until 30 December 2036.

To replace the key (if it is lost or was seen by somebody else), make a new pair, change the secret and the file together, and have every PC enrol the new certificate:

```
openssl req -new -x509 -newkey rsa:2048 -nodes -sha256 -days 3650 -subj "/CN=Reimei Secure Boot/" -keyout reimei.key -out reimei.pem
```

On each PC, once: `sudo mokutil --import /usr/share/reimei/secure-boot/reimei.der`, choose a password, restart, and pick "Enroll MOK" on the blue screen that appears.

The start-up test covers this on every run, with a throwaway key when there is no real one: with Secure Boot on, the kernel has to start on a virtual PC that has the certificate, and has to be refused on one that does not.

## What was left out, and why

| Idea | Why not |
|---|---|
| Compiler settings for newer processors (x86-64-v3) | Such a kernel does not start on processors without AVX2, which includes the 3rd generation Intel Core i3 in the test PC. |
| `mitigations=off` | Turns off the protections against Spectre, Meltdown and similar attacks. It is the one kernel option with a clear speed-up on old Intel processors, and it makes the PC easier to attack from a web page. Not a default; a choice for the owner of each PC. |
| Large memory pages always on | Fedora gives them only to programs that ask. "Always" helps some games and causes hitches in others, and which is which cannot be told without measuring. |
| A loadable scheduler (sched_ext, such as scx_lavd) on by default | The kernel supports it, but it would replace BORE while it runs. One scheduler at a time; BORE needs no extra program running. |
| Forcing the processor to full speed | Left to the desktop's power setting: choose Performance there. |
