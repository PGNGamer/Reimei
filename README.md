# Reimei

A gaming desktop operating system. It plays Linux games natively and Windows games through Proton, and it is set up so that as much as possible works the first time the PC is switched on.

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="branding/kuraboshi/kuraboshi-logo-on-dark.svg">
  <img src="branding/kuraboshi/kuraboshi-logo-on-light.svg" alt="Kuraboshi" height="44">
</picture>

Reimei is made by **Kuraboshi**. Reimei (黎明) is Japanese for daybreak, the dawn of something new. It is built directly on [Fedora](https://fedoraproject.org)'s KDE desktop, and the gaming parts are added from the projects that make them (see [Where the parts come from](#where-the-parts-come-from)). The name is set by `OS_NAME` at the top of `build_files/build.sh`, and the maker's name by `OS_VENDOR` beside it.

> **Status: checked in a virtual PC, not yet on real hardware.** Every build is installed into a virtual PC on GitHub, started, signed in to and checked from the inside, and a PC running the previous version is updated to the new one to prove that nothing is lost. The installer ISO is started and used the same way. A virtual PC has no real graphics card, controller or Wi-Fi, so games, NVIDIA cards and the quirks of real hardware are untested. Test on a spare drive before installing on a PC you rely on.

## What you get

**The gaming base**

- Steam, with Proton for Windows games
- gamescope, MangoHud, vkBasalt, GameMode and umu-launcher
- Graphics drivers already installed: the open AMD and Intel drivers, and NVIDIA's own driver in the two NVIDIA images
- Full video codecs (H.264, H.265, AAC), with the graphics card doing the decoding on AMD and Intel
- Controllers that Steam supports work without setup: wired Xbox, PlayStation, Switch Pro and most others
- The KDE Plasma desktop, with HDR
- A second internal drive (ext4 or btrfs, with a name) is ready from the start, at `/run/media/system/<name>`, so a game library on it is always found
- Updates that install in the background and can be rolled back from the boot menu if one breaks something

**Added by Reimei**

| Addition | What it is for |
|---|---|
| GE-Proton built into the system | Runs Windows games that Valve's Proton does not handle yet, and adds video codecs some games need. It shows up in Steam under Compatibility with no download, and updates with the OS. |
| Heroic Games Launcher | Epic Games, GOG and Amazon Games libraries |
| Lutris | Games from other stores, older games and emulators, each with a ready-made install script |
| Bottles | Windows games and programs that come as a plain installer |
| itch | itch.io games |
| Prism Launcher | Minecraft Java Edition, including modpacks |
| ProtonPlus and Protontricks | Managing Proton versions and fixing individual games |
| Files from Windows | Programs, installers, scripts, shortcuts, disc images and Office documents open with a double-click; installed programs appear in the app menu. See below. |
| LibreOffice | Opens and saves Word, Excel and PowerPoint files. Part of the system, so it works before anything has been downloaded |
| Reimei Setup | An animated welcome and setup window the first time each user signs in. See below. |
| Reimei desktop and boot logo | Reimei wallpaper, colours and logo, and the Reimei logo while the PC starts. See below. |
| Firefox | Mozilla's own build, part of the system, so it is there from the first start and updates with the OS |
| Everyday apps | A picture viewer, a PDF reader, a calculator, a video player and two tools for managing apps |
| Task Manager and Files | Reimei's own task manager and file manager. Files is described below. |

The launchers and apps in the table are downloaded from Flathub the first time the PC is online, a few gigabytes in the background. Until that finishes they are missing from the menu. The list is one file: `system_files/usr/share/reimei/flatpaks.list`.

## Files from Windows

What someone brings from a Windows PC opens with a double-click, with nothing to set up first:

| File | What happens |
|---|---|
| `.exe`, `.msi`, `.msp` | The program runs, or the installer starts |
| `.bat`, `.cmd`, `.vbs`, `.wsf`, `.hta` | The script runs, in a text window where Windows shows one |
| `.lnk`, `.url` | Opens what the shortcut points to, also from a Windows drive or a USB stick |
| `.reg` | Asks first, then adds the settings for Windows programs |
| `.iso`, `.img` | The disc opens as a drive, in Files |
| Word, Excel, PowerPoint, `.rtf`, `.csv`, Visio, Publisher | LibreOffice, with fonts as wide as Microsoft's so that pages stay the same length |
| `.zip`, `.7z`, `.rar`, `.cab` | Ark, the archive app |
| `.chm`, `.hlp` | Windows' own help viewer |
| `.txt`, `.ini`, `.log`, `.ps1` | The text editor, as on Windows |
| Windows fonts | The font viewer, which can install them |

**Windows drives** (NTFS, exFAT, FAT) open in Files and can be written to. If Windows on that drive only sleeps, which is what its normal "fast startup" shutdown does, the drive opens read-only so that nothing on it is damaged; restarting Windows instead of shutting it down clears that. A drive locked with **BitLocker** asks for its password or recovery key.

A file that cannot work here says why: a damaged download, a Microsoft Store app (`.msix`, `.appx`), a program for MS-DOS or for ARM PCs. Access databases (`.mdb`, `.accdb`), Outlook messages (`.msg`) and OneNote files have no app built in.

## Windows programs

Windows programs that are not games work the same way games do: through GE-Proton.

- **Double-click a `.exe` or `.msi`** in the file manager and it runs. The app menu also has **Install Windows Program**, which opens a file picker.
- **Installed programs show up in the app menu.** When an installer finishes, the shortcuts it created are turned into normal menu entries, with the program's own icon. Uninstalling removes them again.
- **Windows Program Settings** opens the Windows settings panel (Windows version, libraries, drives). **Remove Windows Programs** opens the uninstall list.
- Steam's runtime, the Visual C++ runtime and the standard Windows fonts, which most programs expect, are downloaded once. That happens in the background after the first sign-in with internet; a program opened before it is done waits for it. It does not happen on a metered connection or with less than 8 GB free, and then the first program does it.
- Everything installed this way lives in one folder, `~/Games/reimei-windows`. Deleting that folder removes all of it and starts fresh.

What to expect: many ordinary Windows programs and older software run. Some do not, and no Linux system can change that: current Adobe apps, Microsoft 365 desktop apps, Microsoft Store apps, and anything that installs its own Windows driver (some VPNs, anti-virus, hardware tools). Check a program at [appdb.winehq.org](https://appdb.winehq.org) first.

Programs run this way can read and write the files in your home folder, like any other program you start. Only run installers you trust.

## Files

Reimei has its own file manager, **Files**. It is what opens when you click a folder, and it is pinned to the taskbar.

- **Places and drives** are down the left: your folders, the Trash, and every drive with how full it is. A USB stick shows up when you plug it in; the button beside it ejects it so it is safe to unplug.
- **Copy, move, rename and delete** work with the mouse (right-click, or drag onto a folder) and with the usual keys: Ctrl+C, Ctrl+X, Ctrl+V, F2, Delete. Delete moves things to the Trash; Shift+Delete removes them for good after asking.
- **Search** filters the folder as you type. Press Enter to search the folders inside it too.
- **Double-click opens** a file with its app. Files from Windows open as described above. Zip and tar archives have **Unpack here** in the right-click menu.
- "Show in folder" in Firefox, Steam and other apps opens Files.

| What | File |
| --- | --- |
| The window, and everything that touches your files | `system_files/usr/bin/reimei-files` |
| What you see | `system_files/usr/share/reimei/files/index.html` (open it in a browser to see the design with example files) |
| Checks for copy, move, Trash, archives and drives | `python3 tools/test-reimei-files.py` |

Not in this first version: dragging files between Files and other apps, tabs, network folders, and unlocking encrypted drives. KDE's Dolphin is still installed and in the app menu for those.

## The Reimei look

The desktop works like Windows, looks calm and rounded like a Mac, and has one idea of its own: the day. The OS is named after daybreak, so the sun rises and sets on the desktop as it does outside.

- **Like Windows:** the Start button and the Windows key open a Start menu with pinned apps, all apps, search and the power button. The taskbar is always there, with the running apps on it and the clock at the bottom right. Minimise, maximise and close are at the top right of every window. Windows snap to halves and quarters when dragged to an edge or with the Windows key and the arrows; Windows+D shows the desktop, Windows+M minimises everything, Windows+E opens Files, Windows+R runs a command, Windows+Tab shows all windows, and the bottom right corner of the screen clears the desktop.
- **Like a Mac:** the taskbar is a floating glass dock in the middle, windows have round corners and centred titles, and a window slides into the dock when it is minimised.
- **Its own:** the Daybreak landscape on the desktop, the lock screen, the sign-in screen and at the top of the Start menu, which greets the user by the time of day; the slanted horizon bar from the logo under each running app and in every built-in app icon; window buttons in the colours of a sunrise.

| Part | What it is | File |
|---|---|---|
| Taskbar | The dock in the middle and the small tray at the right | `system_files/usr/share/reimei/taskbar.js` |
| Start menu | Pinned apps, all apps, search, account and power | `system_files/usr/share/plasma/plasmoids/org.reimei.start/` |
| Daybreak | The landscape at eight times of day, blended by the clock, with a sun that moves. The length of the day follows the season; it uses no location and no network. Painted by `tools/make-daybreak.py` | `system_files/usr/share/plasma/wallpapers/org.reimei.daybreak/` |
| Window frame | Title bar, buttons, round corners and shadow, for KDE's window manager. Compiled while the image is built, because it must match that exact version | `build_files/window-frame/` |
| Panel style | The glass of the dock, menus and pop-ups, drawn by `tools/make-theme.py`. It is blurred on a PC with a graphics driver; a virtual PC without one shows it almost solid | `system_files/usr/share/plasma/desktoptheme/reimei/` |
| App icons | 30 icons for the built-in apps, drawn by `tools/make-icons.py`. Every other icon comes from KDE's Breeze | `system_files/usr/share/icons/reimei/` |
| Windows keys | Up, Down, M and Shift+M with the Windows key | `system_files/usr/share/kwin/scripts/org.reimei.keys/` |
| Boot logo | Reimei logo centred on black with a spinner below it | `system_files/usr/share/plymouth/themes/reimei/watermark.png` |
| Still wallpapers | Six pictures for anyone who prefers one: Reimei (beam of light with the logo), Dusk, Dawn, Ridge, Aurora and Halo. They are in the wallpaper list and in Reimei Setup | `system_files/usr/share/wallpapers/` |
| Colours | "Reimei" colour scheme: KDE's Breeze Dark with deeper blue-black surfaces and the logo's blue as the accent | `system_files/usr/share/color-schemes/Reimei.colors` |
| Font | Reimei Sans, Reimei's own typeface in the plain, rounded style of modern phone and desktop interfaces, in five weights. Used for the desktop, menus, window titles, the sign-in and lock screens, and Reimei's own screens. It has the Latin alphabet (English and the other European languages written with it); Japanese, Cyrillic and every other script come from the system's other fonts | `system_files/usr/share/fonts/reimei-sans/` |
| App-menu button and About page | Reimei logo | `system_files/usr/share/icons/hicolor/` |

The logo is drawn by `tools/make-logo.py`: a faceted halo rising over a horizon, with the kanji 黎明 under it. There are two versions. The full logo is used where it is large enough to read (boot screen, wallpaper, setup page, About page); the small mark, with a plain sun in place of the kanji, is used for the app-menu button and other small sizes. To change the design, edit that script, then run these in order and commit the result:

```
python3 tools/make-logo.py        # the logo itself (needs fonttools, cairosvg, Noto Sans CJK JP)
python3 tools/make-branding.py    # boot logo, icons, wallpapers, colours (needs Pillow, NumPy)
python3 tools/make-font.py        # the font (needs fonttools, skia-pathops); only after changing a letter
python3 tools/make-theme.py       # the panel style; only after changing it or the colours
python3 tools/make-icons.py       # the app icons; only after changing one
python3 tools/make-daybreak.py    # the landscape; only after changing it (needs Pillow, NumPy)
python3 tools/make-setup-page.py  # the setup and installer pages, which carry the font (needs fonttools, brotli)
```

Accounts that existed before a change to the look get it at their next sign-in, once. What the user chose stays: a wallpaper they picked, a taskbar they rearranged, the apps they pinned and the keys they changed. Two files do that: `system_files/usr/libexec/reimei-look` (settings and keys; raise its `VERSION` when a default changes) and `system_files/usr/share/reimei/update-layout.js` (taskbar and wallpaper; `build.sh` installs it under a numbered name, and a new number runs it again).

## First start

Reimei starts the way Windows does. The installer only asks which drive to use. The first time the installed PC boots, before any login, Reimei's own first-start screens connect to the network and create the first account. If they cannot start, KDE's Plasma Setup, the wizard Fedora's KDE edition uses, does the same job. It runs once. After signing in, Reimei Setup (below) opens for wallpaper, colours and extra apps.

## Reimei Setup

The first time a user signs in, a full-window setup page opens. It has five animated steps: welcome, a choice of wallpapers (Daybreak first) and five accent colours, extra apps (Discord, OBS Studio, Spotify, VLC, RetroArch, Google Chrome, GIMP), a short "how it works here", and a finish screen that shows the extras installing. Choices apply straight away. It can be reopened from the app menu as **Reimei Setup**, and closing it counts as done.

| Part | File |
|---|---|
| The page (design, text, animations, the list of extra apps) | `branding/setup/setup-page.html`, then run `python3 tools/make-setup-page.py` |
| The window that shows it and carries out the choices | `system_files/usr/bin/reimei-setup` |
| A copy that opens in any web browser, for previewing | `branding/setup/preview.html` |

To add an extra app, add it to `EXTRAS` in both the page and `reimei-setup`; the window refuses anything not on its own list.

Each extra app shows a plain pictogram. When the PC is online, the window looks up each app's own icon on Flathub and the page swaps it in; offline, and in the browser preview, the pictograms stay.

## Updates and security

- **The images are rebuilt every day.** The build workflow runs daily and starts from Fedora's current image, so each build carries whatever security fixes Fedora has released: kernel, graphics drivers, system libraries and the rest. Steam, the NVIDIA driver, GE-Proton, umu-launcher and Firefox are refreshed in the same build.
- **A build is published only after it has been tried.** Each build is installed into a virtual PC and checked, and virtual PCs running the version that is published today and the last one from before Reimei's own base are updated to the new one and checked again: the account, the files and the installed apps have to survive. If any of that fails, nothing is published.
- **PCs update themselves.** Reimei's updater (`reimei-update`) looks for updates a quarter of an hour after the PC starts and every six hours after that. It downloads the new system in the background, which takes over at the next restart, and updates the apps from Flathub. It waits while a laptop's battery is low or the connection is metered, and catches up soon after. Nobody has to press anything.
- **A bad update can be undone.** The previous version stays on the PC and can be chosen from the boot menu.
- **What it depends on.** Fixes arrive when Fedora ships them (and, for Steam, codecs and the NVIDIA driver, when RPM Fusion does). If the daily build fails, PCs simply stay on the last good version until it is fixed; GitHub emails the repository owner when a run fails. The workflow also keeps its own schedule alive, because GitHub otherwise pauses scheduled runs in a repository that has had no activity for 60 days.
- **Older NVIDIA cards.** The `reimei-nvidia-legacy` image uses NVIDIA's long-term driver for those cards, which gets security fixes but no new features, for as long as NVIDIA supports it.

## What will not work

- **Games with kernel-level anti-cheat that blocks Linux.** Valorant, Fortnite, the recent Call of Duty and Battlefield games, Apex Legends, Rainbow Six Siege, League of Legends and a few others refuse to run on any Linux system. No setting changes that; those games need Windows. Check a specific game at [areweanticheatyet.com](https://areweanticheatyet.com) and [protondb.com](https://www.protondb.com).
- **NVIDIA cards older than the GTX 900 series.** NVIDIA no longer makes a driver for them. The older-NVIDIA image covers the GTX 900 and 10 series; it will not get new driver features, and on a laptop with both Intel and NVIDIA graphics the desktop runs on the Intel chip and games use the NVIDIA one.
- **Xbox wireless controllers, for now.** The drivers for the Xbox wireless adapter and for Xbox controllers over Bluetooth are not part of Linux itself and are not in the image yet. Xbox controllers work with a cable. Those drivers are planned with Reimei's own kernel.
- **NVIDIA cards with Secure Boot switched on, until Reimei's key was added.** See [Secure Boot](#secure-boot).

## One installer for every PC

There is one installer. It carries the AMD/Intel image, which starts on any PC. After the first start, once the PC is online, `reimei-graphics-match` looks at the graphics card. On a PC with an NVIDIA card it downloads the image with the right NVIDIA driver (see the table below), and a notice asks for a restart, which switches to it. Until that restart an NVIDIA card runs on the basic built-in driver, which is slow for games. The same check runs after every start, so a PC follows a later change of graphics card too. A PC that was deliberately moved to some other image is left alone.

## The three images

| Image | For | Graphics driver |
|---|---|---|
| `ghcr.io/pgngamer/reimei` | AMD and Intel graphics | The open drivers that are part of Linux and Mesa |
| `ghcr.io/pgngamer/reimei-nvidia` | NVIDIA GTX 16-series and every RTX card | NVIDIA's current driver with its open kernel module |
| `ghcr.io/pgngamer/reimei-nvidia-legacy` | Older NVIDIA: GTX 900 and 10 series, including laptop chips such as the GTX 960M | NVIDIA's 580 long-term driver |

All three are the same Reimei; only the graphics driver differs. The NVIDIA drivers come from RPM Fusion, and their kernel part is compiled during the build for the exact kernel in the image (`build_files/graphics.sh`). Processors are not a concern: any 64-bit Intel or AMD processor from roughly the last ten years runs it, including the Core i5-6300HQ.

## Building it

GitHub does the building. The repository is `PGNGamer/reimei`.

- **Build Reimei** runs after every change pushed to `main`, and once a day. It builds the three images, tries the AMD/Intel one in a virtual PC as described under [Updates and security](#updates-and-security), and publishes all three together once everything is green. Pictures of the virtual PC's screen are kept with each run, under Artifacts.
- To build on your own Linux PC instead: `just build` (needs podman and [just](https://just.systems)), then `just test localhost/reimei:latest` to try the result in a virtual PC.
- The three images must be public, because PCs download them without a login. Check once at `github.com/PGNGamer?tab=packages`: if a package says Private, open it, go to Package settings and change its visibility to Public.
- **Build installer ISO** is started by hand: on the Actions tab choose it, press **Run workflow**, and leave the variant on `amd-intel` (the installer for everybody; the other two exist for testing) and the tag on `latest`. Before the ISO is handed out it is started in a virtual PC, installs Reimei there, and the installed PC is checked. It also publishes the files the USB Creator downloads to the `usb-media` release. Download the ISO from the **Artifacts** section at the bottom of that run's page (you need to be signed in to GitHub). The ISO starts with Reimei's own installer screens (`installer/ui/`): a welcome, a list of drives to choose from, and a confirmation before anything is erased. They write the choice into an answer file and hand over to Fedora's installer (Anaconda), which does the partitioning and installing and shows the progress, with the Reimei name, logo and dark sidebar. If the Reimei screens fail to start, or "Use the standard installer" is chosen, Anaconda asks its own questions. The ISO is made with [build-container-installer](https://github.com/JasonN3/build-container-installer); `installer/lorax_templates/reimei.tmpl.in` is what puts all of this into it.

## Installing it

**On Windows, with the Reimei USB Creator:** download `ReimeiUSBCreator.exe` from the [usb-media release](https://github.com/PGNGamer/Reimei/releases/tag/usb-media) and run it. It downloads Reimei, checks the download, erases the USB drive you choose and makes it bootable. It is not signed yet, so Windows shows a "Windows protected your PC" notice; choose More info, then Run anyway. Drives made this way start on UEFI PCs (anything from about 2012 on), not on older BIOS-only PCs. Its source is in `installer/usb-creator/`; the **Build USB Creator** workflow builds it and tests it against a virtual disk.

**Or by hand, from the ISO:**

1. Download the installer ISO from the latest **Build installer ISO** run (variant `amd-intel`) and unzip it.
2. Write the ISO to a USB stick of 16 GB or more with Rufus (ISO mode), Fedora Media Writer, Ventoy or balenaEtcher.
3. Boot the PC from the stick and follow the installer. It erases the drive you install to.
4. Leave the PC online after the first start so the default apps can download.

A PC already running a Fedora Atomic desktop (Kinoite, Silverblue and the like) can switch without reinstalling, using the image for its graphics:

```
sudo bootc switch ghcr.io/pgngamer/reimei:latest
sudo bootc switch ghcr.io/pgngamer/reimei-nvidia:latest
sudo bootc switch ghcr.io/pgngamer/reimei-nvidia-legacy:latest
```

### Secure Boot

- **AMD and Intel graphics:** Secure Boot can stay on. The image uses Fedora's kernel, which is signed with a key PCs already trust.
- **NVIDIA graphics:** Secure Boot can stay on once the PC was told to trust Reimei's key, because the NVIDIA driver's kernel part is compiled and signed during Reimei's build. Until then the kernel refuses to load it, and the screen runs on a basic driver that is too slow for games. Switching Secure Boot off in the BIOS works as well.
- **Adding the key, once for each PC:** Reimei shows a message with a "Set it up" button when it is needed, and the steps are explained there. Without the desktop: `sudo /usr/libexec/reimei-secure-boot-key enroll`, restart, press a key on the blue screen, then Enroll MOK, Continue, Yes, the password `reimei`, Reboot.
- **The key itself:** the public half is `kernel/secure-boot/reimei.pem`. The private half is the repository secret `REIMEI_SECURE_BOOT_KEY`; pull requests do not get it and sign with a throwaway key, and such images are never published.
- **If a version cannot start with Secure Boot on** (an image says whose key its kernel is signed with in its `org.reimei.kernel-signer` label), a PC that has it on does not download that version. It keeps running the one it has, its apps are still updated, and the user gets a message about it.

## Changing it

| To change | Edit |
|---|---|
| The OS name or default PC name | `OS_NAME` and `OS_HOSTNAME` in `build_files/build.sh` |
| Apps installed on first boot | `system_files/usr/share/reimei/flatpaks.list` |
| Programs built into the system itself | add a `dnf5 install -y <package>` line to `build_files/base.sh` |
| The taskbar, Start menu, window frame, icons or Daybreak | the files in the table under "The Reimei look" |
| The logo, still wallpapers or colours | `tools/make-logo.py` and `tools/make-branding.py`, for other colours also the ones at the top of `tools/make-theme.py`. Then run `make-logo.py`, `make-branding.py`, `make-theme.py` and `make-setup-page.py`, in that order |
| Any other system file or setting | put the file under `system_files/` at the path it should have on the PC |
| The Fedora release it is built on | `BASE_IMAGE` in `Containerfile`, and `FEDORA_VERSION` in `.github/workflows/build-disk.yml` for the installer. Raise the two together. |
| How often PCs look for updates | `system_files/usr/lib/systemd/system/reimei-update.timer` |

Every change pushed to the `main` branch rebuilds the images, and installed PCs pick the new version up with their next update, provided the build passed its checks.

## Before selling PCs with it

- **Sign the images.** Create a key with `cosign generate-key-pair` (empty password), add the contents of `cosign.key` as a repository secret named `SIGNING_SECRET`, and commit `cosign.pub`. The build then signs every image. Never upload `cosign.key` itself.
- **Check the licences for what is preinstalled.** Steam and the NVIDIA driver are proprietary and have their own redistribution terms, and the full video codecs are covered by patents in some countries. Fedora's name and logo belong to the Fedora Project; Reimei does not use them, and "built on Fedora" is the accurate way to describe it. Read those terms, or have a lawyer read them, before shipping on hardware you sell.
- **Finish the look.** The boot logo, wallpapers, colours, taskbar, menu logo, first-start and setup screens are Reimei's, and the installer starts with Reimei's own screens. Fedora's installer still shows through if those screens fail, with the Reimei name and colours.

## Where the parts come from

Reimei is put together from these, each taken from the project that makes it. Nothing comes through another gaming distribution.

| Part | From | How it gets in |
|---|---|---|
| The system itself: kernel, KDE Plasma, Mesa graphics drivers, gamescope, MangoHud, vkBasalt, GameMode | [Fedora](https://fedoraproject.org) (the `fedora-kinoite` image and Fedora's packages) | `Containerfile`, `build_files/base.sh` |
| Steam, full video codecs, NVIDIA drivers | [RPM Fusion](https://rpmfusion.org), checked against the signing keys Fedora ships | `build_files/base.sh`, `build_files/graphics.sh` |
| umu-launcher | [Open Wine Components](https://github.com/Open-Wine-Components/umu-launcher), its own release | `build_files/base.sh` |
| GE-Proton | [GloriousEggroll](https://github.com/GloriousEggroll/proton-ge-custom), its own release, checksum checked | `build_files/build.sh` |
| Firefox | [Mozilla](https://www.mozilla.org/firefox/), its own release, checksum checked | `build_files/build.sh` |
| Apps | [Flathub](https://flathub.org) | `system_files/usr/share/reimei/flatpaks.list` |
| The desktop look, first start, setup, Files, Task Manager, Windows program support, updater, installer screens, USB Creator | Reimei | `system_files/`, `installer/`, `branding/`, `tools/` |

The Reimei colour scheme is derived from KDE's Breeze Dark (`branding/BreezeDark.colors`, LGPL-2.0-or-later). The setup page embeds the Inter typeface, and the kanji in the logo are outlines from Noto Sans CJK JP (both SIL Open Font License). The installer ISO is assembled with [build-container-installer](https://github.com/JasonN3/build-container-installer) around Fedora's installer.

**Earlier versions.** Until January 2027 Reimei was built on top of Bazzite. A PC installed from that version moves to the current one with an ordinary update and keeps its accounts, files and apps; `reimei-migrate` then removes the few settings the old base left behind, and Lutris, which was part of the old base, is installed again from Flathub with its games kept. The repository was first set up from Universal Blue's image-template (Apache-2.0, the licence in `LICENSE`). The build has been rewritten since, and that credit stays here because the licence asks for it.
