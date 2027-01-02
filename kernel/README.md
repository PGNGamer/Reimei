# kernel/

Everything that turns Fedora's kernel into Reimei's. `docs/kernel.md` explains what the kernel is and why; this file is about the files here.

| File | What it is |
|---|---|
| `build-kernel.sh` | Builds the kernel packages from Fedora's kernel source package. Run inside a Fedora container (the header of the file shows how). `build-kernel.sh prepare` stops before the long compile, after checking the patch and the configuration. |
| `reimei.config` | The kernel options Reimei changes, in the kernel's own `.config` format. |
| `REVISION` | The `N` in `.reimeiN`. Raise it whenever `reimei.config` or a patch changes, so PCs see the new build as newer. |
| `patches/` | The BORE scheduler, one file per kernel version it was made for. |
| `test/Containerfile` | Plain Fedora plus Reimei's kernel, for the start-up test and the NVIDIA build check. |
| `out/` | Where the packages land. Not in git. |

The script that puts the kernel into the image is `build_files/kernel/install.sh`.

## patches/

The files are copies from <https://github.com/firelzrd/bore-scheduler> (`patches/stable`), unchanged, under that project's licence (GPL-2.0, like the kernel). BORE is released for one exact kernel version at a time, and a patch made for 7.3.10 does not fit 7.3.9. So several are kept, named `<series>-<letter>-bore-<BORE version>.patch`:

| File | From the BORE repository | Made for |
|---|---|---|
| `7.3-a-bore-7.0.4.patch` | commit `19cfa07`, `0001-linux7.3-rc2-bore-7.0.4.patch` | Linux 7.3 up to 7.3.9 |
| `7.3-b-bore-7.0.6.patch` | commit `09d4173`, `0001-linux7.3.10-bore-7.0.6.patch` | Linux 7.3.10 and later |
| `7.4-a-bore-7.0.6.patch` | commit `09d4173`, `0001-linux7.4-rc7-bore-7.0.6.patch` | Linux 7.4 |

The build tries the files for the kernel's series from the last letter to the first and uses the first one that fits exactly. For a new series, add the new file from the BORE repository, and a line here.
