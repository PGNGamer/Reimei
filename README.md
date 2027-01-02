# Reimei

A gaming desktop operating system. It plays Linux games natively and Windows games through Proton, and it is set up so that as much as possible works the first time the PC is switched on.

Reimei is built on [Bazzite](https://bazzite.gg) (Fedora). Reimei (黎明) is Japanese for daybreak, the dawn of something new. The name is set by `OS_NAME` at the top of `build_files/build.sh`.

> **Status: the images build; nothing has been booted yet.** All three images build and publish on GitHub. No PC has been started from one yet, so the boot logo, the desktop defaults, Windows program support and the setup window are still untested on real hardware. The installer ISO builds too, but has not been booted either. Test on a spare drive before installing on a PC you rely on.

## The from-scratch kernel (in progress)

Reimei is being rebuilt from the ground up on its own kernel, written from scratch for games. It lives in [`kernel/`](kernel/README.md) and today boots and runs a small game in an emulator; it has not run on a real PC yet and cannot run existing PC games. Until it can replace it, everything below describes the Reimei you can install today.

## What you get

**From Bazzite, unchanged**

- Steam, with Proton for Windows games, and Lutris
- gamescope, MangoHud, vkBasalt, umu-launcher, winetricks
- A gaming kernel, controller support, HDR, and graphics drivers already installed (the NVIDIA image includes NVIDIA's driver)
- The KDE Plasma desktop
- Updates that install in the background and can be rolled back from the boot menu if one breaks something

**Added by Reimei**

| Addition | What it is for |
|---|---|
| GE-Proton built into the system | Runs Windows games that Valve's Proton does not handle yet, and adds video codecs some games need. It shows up in Steam under Compatibility with no download, and updates with the OS. |
| Heroic Games Launcher | Epic Games, GOG and Amazon Games libraries |
| Bottles | Windows games and programs that come as a plain installer |
| itch | itch.io games |
| Prism Launcher | Minecraft Java Edition, including modpacks |
| ProtonPlus and Protontricks | Managing Proton versions and fixing individual games |
| Windows programs (`.exe`, `.msi`) | Double-click to run or install; installed programs appear in the app menu. See below. |
| Reimei Setup | An animated welcome and setup window the first time each user signs in. See below. |
| Reimei desktop and boot logo | Reimei wallpaper, colours and logo, and the Reimei logo while the PC starts. See below. |
| Firefox and basic desktop apps | The official Bazzite installer adds these; this installer does not, so Reimei installs them itself |

The launchers and apps in the table are downloaded from Flathub the first time the PC is online, a few gigabytes in the background. Until that finishes they are missing from the menu. The list is one file: `system_files/usr/share/reimei/flatpaks.list`.

## Windows programs

Windows programs that are not games work the same way games do: through GE-Proton.

- **Double-click a `.exe` or `.msi`** in the file manager and it runs. The app menu also has **Install Windows Program**, which opens a file picker.
- **Installed programs show up in the app menu.** When an installer finishes, the shortcuts it created are turned into normal menu entries, with the program's own icon. Uninstalling removes them again.
- **Windows Program Settings** opens the Windows settings panel (Windows version, libraries, drives). **Remove Windows Programs** opens the uninstall list.
- The first time, it downloads the Visual C++ runtime and the standard Windows fonts, which most programs expect. That takes a few minutes and needs internet.
- Everything installed this way lives in one folder, `~/Games/reimei-windows`. Deleting that folder removes all of it and starts fresh.

What to expect: many ordinary Windows programs and older software run. Some do not, and no Linux system can change that: current Adobe apps, Microsoft 365 desktop apps, Microsoft Store apps, and anything that installs its own Windows driver (some VPNs, anti-virus, hardware tools). Check a program at [appdb.winehq.org](https://appdb.winehq.org) first.

Programs run this way can read and write the files in your home folder, like any other program you start. Only run installers you trust.

## Files

Reimei has its own file manager, **Files**. It is what opens when you click a folder, and it is pinned to the taskbar.

- **Places and drives** are down the left: your folders, the Trash, and every drive with how full it is. A USB stick shows up when you plug it in; the button beside it ejects it so it is safe to unplug.
- **Copy, move, rename and delete** work with the mouse (right-click, or drag onto a folder) and with the usual keys: Ctrl+C, Ctrl+X, Ctrl+V, F2, Delete. Delete moves things to the Trash; Shift+Delete removes them for good after asking.
- **Search** filters the folder as you type. Press Enter to search the folders inside it too.
- **Double-click opens** a file with its app. A `.exe` or `.msi` starts the Windows support described above. Zip and tar archives have **Unpack here** in the right-click menu.
- "Show in folder" in Firefox, Steam and other apps opens Files.

| What | File |
| --- | --- |
| The window, and everything that touches your files | `system_files/usr/bin/reimei-files` |
| What you see | `system_files/usr/share/reimei/files/index.html` (open it in a browser to see the design with example files) |
| Checks for copy, move, Trash, archives and drives | `python3 tools/test-reimei-files.py` |

Not in this first version: dragging files between Files and other apps, tabs, network folders, and unlocking encrypted drives. KDE's Dolphin is still installed and in the app menu for those.

## The Reimei look

| Part | What it is | File |
|---|---|---|
| Boot logo | Reimei logo centred on black with a spinner below it | `system_files/usr/share/plymouth/themes/reimei/watermark.png` |
| Wallpaper | Six wallpapers. "Reimei" (beam of light with the logo) is the default for desktop, lock screen and login screen; Dusk, Dawn, Ridge, Aurora and Halo are in the wallpaper list and in Reimei Setup | `system_files/usr/share/wallpapers/` |
| Colours | "Reimei" colour scheme: KDE's Breeze Dark with deeper blue-black surfaces and the logo's blue as the accent | `system_files/usr/share/color-schemes/Reimei.colors` |
| Font | Reimei Sans, Reimei's own typeface in the plain, rounded style of modern phone and desktop interfaces, in five weights. Used for the desktop, menus, window titles, the sign-in and lock screens, and Reimei's own screens. It has the Latin alphabet (English and the other European languages written with it); Japanese, Cyrillic and every other script come from the system's other fonts | `system_files/usr/share/fonts/reimei-sans/` |
| App-menu button and About page | Reimei logo | `system_files/usr/share/icons/hicolor/` |

The logo is drawn by `tools/make-logo.py`: a faceted halo rising over a horizon, with the kanji 黎明 under it. There are two versions. The full logo is used where it is large enough to read (boot screen, wallpaper, setup page, About page); the small mark, with a plain sun in place of the kanji, is used for the app-menu button and other small sizes. To change the design, edit that script, then run these in order and commit the result:

```
python3 tools/make-logo.py        # the logo itself (needs fonttools, cairosvg, Noto Sans CJK JP)
python3 tools/make-branding.py    # boot logo, icons, wallpapers, colours (needs Pillow, NumPy)
python3 tools/make-font.py        # the font (needs fonttools, skia-pathops); only after changing a letter
python3 tools/make-setup-page.py  # the setup and installer pages, which carry the font (needs fonttools, brotli)
```

The desktop settings apply to new user accounts. Someone who already has an account on the PC keeps their own wallpaper, colours and font and can pick the Reimei ones in System Settings. The panel layout, taskbar pins and window style are still Bazzite's. Bazzite's own welcome app (Bazzite Portal) no longer opens by itself but is still in the app menu.

## First start

Reimei starts the way Windows does. The installer only asks which drive to use. The first time the installed PC boots, before any login, a setup wizard asks for language, keyboard, time zone and network and creates the first account. That wizard is KDE's Plasma Setup, the one Fedora's KDE edition uses; Bazzite removes it and Reimei puts it back. It runs once. After signing in, Reimei Setup (below) opens for wallpaper, colours and extra apps.

## Reimei Setup

The first time a user signs in, a full-window setup page opens instead of Bazzite's welcome app. It has five animated steps: welcome, a choice of six wallpapers and five accent colours, extra apps (Discord, OBS Studio, Spotify, VLC, RetroArch, Google Chrome, LibreOffice, GIMP), a short "how it works here", and a finish screen that shows the extras installing. Choices apply straight away. It can be reopened from the app menu as **Reimei Setup**, and closing it counts as done.

| Part | File |
|---|---|
| The page (design, text, animations, the list of extra apps) | `branding/setup/setup-page.html`, then run `python3 tools/make-setup-page.py` |
| The window that shows it and carries out the choices | `system_files/usr/bin/reimei-setup` |
| A copy that opens in any web browser, for previewing | `branding/setup/preview.html` |

The page was tested in a browser, at desktop and phone width and with a stand-in for the operating system. The window program uses GTK and WebKit, which could not be run here, so it is the least proven part of this repository. To add an extra app, add it to `EXTRAS` in both the page and `reimei-setup`; the window refuses anything not on its own list.

Each extra app shows a plain pictogram. When the PC is online, the window looks up each app's own icon on Flathub and the page swaps it in; offline, and in the browser preview, the pictograms stay.

## Updates and security

- **The images are rebuilt every day.** The build workflow runs daily and starts from Bazzite's current `stable` image, so each build carries whatever security fixes Fedora and Bazzite have released: kernel, graphics drivers, system libraries, Steam and the rest. GE-Proton is refreshed in the same build.
- **PCs update themselves.** This is Bazzite's own behaviour, unchanged: the system and the apps are downloaded in the background and the new system takes over at the next restart. Nobody has to press anything.
- **A bad update can be undone.** The previous version stays on the PC and can be chosen from the boot menu.
- **What it depends on.** Fixes arrive when Bazzite ships them, so Reimei is never ahead of Bazzite. If the daily build fails, PCs simply stay on the last good version until it is fixed; GitHub emails the repository owner when a run fails. The workflow also keeps its own schedule alive, because GitHub otherwise pauses scheduled runs in a repository that has had no activity for 60 days.
- **Older NVIDIA cards.** The `reimei-nvidia-legacy` image uses NVIDIA's long-term driver for those cards, which gets security fixes but no new features, for as long as NVIDIA supports it.

## What will not work

- **Games with kernel-level anti-cheat that blocks Linux.** Valorant, Fortnite, the recent Call of Duty and Battlefield games, Apex Legends, Rainbow Six Siege, League of Legends and a few others refuse to run on any Linux system. No setting changes that; those games need Windows. Check a specific game at [areweanticheatyet.com](https://areweanticheatyet.com) and [protondb.com](https://www.protondb.com).
- **NVIDIA cards older than the GTX 900 series.** NVIDIA no longer makes a driver for them. The older-NVIDIA image covers the GTX 900 and 10 series; it will not get new driver features, and on a laptop with both Intel and NVIDIA graphics the desktop runs on the Intel chip and games use the NVIDIA one.
- **Bazzite's rebase and rollback helper** still points at the official Bazzite images, because the files it reads are left untouched on purpose. Normal updates follow Reimei. Do not use that helper to change branch unless you mean to move the PC to stock Bazzite.

## One installer for every PC

There is one installer. It carries the AMD/Intel image, which starts on any PC. After the first start, once the PC is online, `reimei-graphics-match` looks at the graphics card. On a PC with an NVIDIA card it downloads the image with the right NVIDIA driver (see the table below), and a notice asks for a restart, which switches to it. Until that restart an NVIDIA card runs on the basic built-in driver, which is slow for games. The same check runs after every start, so a PC follows a later change of graphics card too. A PC that was deliberately moved to some other image is left alone.

## The three images

| Image | For | Built on |
|---|---|---|
| `ghcr.io/pgngamer/reimei` | AMD and Intel graphics | `bazzite:stable` |
| `ghcr.io/pgngamer/reimei-nvidia` | NVIDIA GTX 16-series and every RTX card | `bazzite-nvidia-open:stable` |
| `ghcr.io/pgngamer/reimei-nvidia-legacy` | Older NVIDIA: GTX 900 and 10 series, including laptop chips such as the GTX 960M | `bazzite-nvidia:stable` |

All three get exactly the same Reimei changes. Processors are not a concern: any 64-bit Intel or AMD processor from roughly the last ten years runs it, including the Core i5-6300HQ.

## Building it

GitHub does the building. The repository is `PGNGamer/reimei`.

- **Build container image** runs after every change pushed to `main`, and once a day. It takes about a quarter of an hour. When all three jobs are green, the images are published.
- The three images must be public, because PCs download them without a login. Check once at `github.com/PGNGamer?tab=packages`: if a package says Private, open it, go to Package settings and change its visibility to Public.
- **Build installer ISO** is started by hand: on the Actions tab choose it, press **Run workflow**, and leave the variant on `amd-intel` (the installer for everybody; the other two exist for testing). It takes about twenty minutes, and also publishes the files the USB Creator downloads to the `usb-media` release. Download the ISO from the **Artifacts** section at the bottom of that run's page (you need to be signed in to GitHub). The ISO starts with Reimei's own installer screens (`installer/ui/`): a welcome, a list of drives to choose from, and a confirmation before anything is erased. They write the choice into an answer file and hand over to Fedora's installer (Anaconda), which does the partitioning and installing and shows the progress, with the Reimei name, logo and dark sidebar. If the Reimei screens fail to start, or "Use the standard installer" is chosen, Anaconda asks its own questions. The ISO is made with [build-container-installer](https://github.com/JasonN3/build-container-installer); `installer/lorax_templates/reimei.tmpl.in` is what puts all of this into it.

## Installing it

**On Windows, with the Reimei USB Creator:** download `ReimeiUSBCreator.exe` from the [usb-media release](https://github.com/PGNGamer/Reimei/releases/tag/usb-media) and run it. It downloads Reimei, checks the download, erases the USB drive you choose and makes it bootable. It is not signed yet, so Windows shows a "Windows protected your PC" notice; choose More info, then Run anyway. Drives made this way start on UEFI PCs (anything from about 2012 on), not on older BIOS-only PCs. Its source is in `installer/usb-creator/`; the **Build USB Creator** workflow builds it and tests it against a virtual disk.

**Or by hand, from the ISO:**

1. Download the installer ISO from the latest **Build installer ISO** run (variant `amd-intel`) and unzip it.
2. Write the ISO to a USB stick of 16 GB or more with Rufus (ISO mode), Fedora Media Writer, Ventoy or balenaEtcher.
3. Boot the PC from the stick and follow the installer. It erases the drive you install to.
4. Leave the PC online after the first start so the default apps can download.

A PC already running Bazzite or another Fedora Atomic system can switch without reinstalling, using the image for its graphics:

```
sudo bootc switch ghcr.io/pgngamer/reimei:latest
sudo bootc switch ghcr.io/pgngamer/reimei-nvidia:latest
sudo bootc switch ghcr.io/pgngamer/reimei-nvidia-legacy:latest
```

Secure Boot: Bazzite's kernel is signed with Universal Blue's key, which has to be enrolled once. Either turn Secure Boot off in the BIOS, or enrol the key when the PC offers to after installing (the installer sets it up; the password it asks for is `universalblue`). [Bazzite's documentation](https://docs.bazzite.gg) has the details in its Secure Boot section.

## Changing it

| To change | Edit |
|---|---|
| The OS name or default PC name | `OS_NAME` and `OS_HOSTNAME` in `build_files/build.sh` |
| Apps installed on first boot | `system_files/usr/share/reimei/flatpaks.list` |
| Programs built into the system itself | add a `dnf5 install -y <package>` line to `build_files/build.sh` |
| The logo, wallpapers or colours | `tools/make-logo.py` and `tools/make-branding.py`, then run the three scripts under "The Reimei look" |
| Any other system file or setting | put the file under `system_files/` at the path it should have on the PC |
| The Bazzite version it is built on | `base_image` in `.github/workflows/build.yml` |

Every change pushed to the `main` branch rebuilds the images, and installed PCs pick the new version up with their next update.

## Before selling PCs with it

- **Sign the images.** Create a key with `cosign generate-key-pair` (empty password), add the contents of `cosign.key` as a repository secret named `SIGNING_SECRET`, and commit `cosign.pub`. The build then signs every image. Never upload `cosign.key` itself.
- **Check the licences for what is preinstalled.** Bazzite is Apache-2.0 and its name and logo belong to its project, so describe this as "based on Bazzite". Steam and the NVIDIA driver are proprietary and have their own redistribution terms. Read those, or have a lawyer read them, before shipping them on hardware you sell.
- **Finish the look.** The boot logo, wallpapers, colours, menu logo and setup screen are Reimei's, and the installer carries the Reimei name and logo. The installer's pages themselves still have Fedora's layout and light colours, and the panel layout on the desktop is Bazzite's.

## Where this came from

The build setup is Universal Blue's [image-template](https://github.com/ublue-os/image-template) (Apache-2.0), with these changes: two image variants in `build.yml`, signing made optional until a key is added, a simpler ISO-only `build-disk.yml`, and the Reimei files in `build_files/`, `system_files/`, `branding/` and `tools/`. The Reimei colour scheme is derived from KDE's Breeze Dark (`branding/BreezeDark.colors`, LGPL-2.0-or-later). The setup page embeds the Inter typeface, and the kanji in the logo are outlines from Noto Sans CJK JP (both SIL Open Font License).
