#!/usr/bin/python3
"""The Reimei installer's own screens.

Runs on the installer USB, before Fedora's installer (Anaconda) starts. It shows
installer/ui/index.html full screen, asks which drive to use, and writes that
answer to /run/install/ks.cfg. (The account, language, keyboard and time zone are
asked later, by the first-start setup on the installed PC.) Anaconda reads that file when it starts and carries out the
installation without asking anything more. This program never touches a drive
itself: partitioning and installing are done by Anaconda.

If it exits without writing the file (the person chose the standard installer, or
something here failed), Anaconda simply starts as usual and asks its own questions.

    app.py             show the screens
    app.py --selftest  print the drives it would offer and a sample answer file, then exit
"""

import json
import os
import re
import subprocess
import sys
from pathlib import Path

PAGE = Path(__file__).resolve().parent / "index.html"
KICKSTART = Path(os.environ.get("REIMEI_KICKSTART", "/run/install/ks.cfg"))
READY_FILE = Path(os.environ.get("REIMEI_READY_FILE", "/run/reimei-installer/ready"))
DEFAULTS_KS = "/usr/share/anaconda/interactive-defaults.ks"
# Files shared with the start script: it runs Anaconda when GO appears, sends Anaconda's
# output to OUT, and writes Anaconda's exit code to EXIT.
RUN_DIR = Path(os.environ.get("REIMEI_RUN_DIR", "/run/reimei-installer"))
GO, OUT, EXIT, FALLBACK = RUN_DIR / "go", RUN_DIR / "anaconda.out", RUN_DIR / "anaconda.exit", RUN_DIR / "fallback"
# Tells the start script that the person restarts the PC, not the script
SECURE_BOOT = RUN_DIR / "secure-boot"
EFIVARS = Path(os.environ.get("REIMEI_EFIVARS", "/sys/firmware/efi/efivars"))
MIN_DISK_BYTES = 50 * 1000 ** 3

def run(command):
    try:
        return subprocess.run(command, capture_output=True, text=True, check=False).stdout
    except OSError:
        return ""


def installer_disk():
    """Name of the drive the installer itself is running from, so it is never offered."""
    source = run(["findmnt", "-no", "SOURCE", "/run/install/repo"]).strip()
    if not source:
        return None
    parent = run(["lsblk", "-no", "PKNAME", source]).strip().splitlines()
    return (parent[0] if parent and parent[0] else os.path.basename(source)) or None


def describe_contents(disk):
    """A short plain description of what is on a drive now, to help pick the right one."""
    found = []
    for part in disk.get("children") or []:
        fstype, label = (part.get("fstype") or ""), (part.get("label") or "")
        if fstype == "ntfs":
            found.append("Windows" + (f" ({label})" if label else ""))
        elif fstype in ("ext4", "btrfs", "xfs"):
            found.append("Linux" + (f" ({label})" if label else ""))
        elif fstype == "vfat" and label:
            found.append(label)
        elif fstype == "crypto_LUKS":
            found.append("Encrypted data")
        elif fstype in ("exfat", "apfs", "hfsplus"):
            found.append(label or fstype)
    seen = []
    for item in found:
        if item not in seen:
            seen.append(item)
    return seen[:4]


def list_disks(lsblk_json=None, skip=None):
    """Drives Reimei could be installed on."""
    if lsblk_json is None:
        lsblk_json = run(["lsblk", "-J", "-b", "-o", "NAME,SIZE,MODEL,VENDOR,TYPE,TRAN,RM,RO,FSTYPE,LABEL"])
        skip = installer_disk()
    try:
        devices = json.loads(lsblk_json).get("blockdevices", [])
    except ValueError:
        return []
    disks = []
    for device in devices:
        name = device.get("name") or ""
        if device.get("type") != "disk" or name == skip or name.startswith(("zram", "loop", "sr", "ram")):
            continue
        if device.get("ro") in (True, 1, "1"):
            continue
        size = int(device.get("size") or 0)
        if size <= 0:
            continue
        model = " ".join(((device.get("vendor") or "").strip() + " " + (device.get("model") or "").strip()).split())
        transport = (device.get("tran") or "").lower()
        disks.append({
            "name": name,
            "size": size,
            "model": model or "Drive",
            "connection": {"nvme": "NVMe", "sata": "SATA", "ata": "SATA", "usb": "USB", "mmc": "eMMC"}.get(transport, "Internal"),
            "removable": device.get("rm") in (True, 1, "1") or transport == "usb",
            "contents": describe_contents(device),
            "too_small": size < MIN_DISK_BYTES,
        })
    return disks


def check_answers(answers, disks):
    """Return (chosen drive name, None) or (None, message for the person)."""
    if not isinstance(answers, dict):
        return None, "The answers did not arrive. Please try again."
    disk = next((d for d in disks if d["name"] == answers.get("disk")), None)
    if disk is None:
        return None, "Choose the drive to install on."
    if disk["too_small"]:
        return None, "That drive is too small. Reimei needs at least 50 GB."
    return disk["name"], None


def kickstart_text(disk, mode="cmdline"):
    """The answer file for Anaconda. Anaconda does the erasing, partitioning and installing."""
    return "\n".join([
        "# Written by the Reimei installer from the answers given on its screens.",
        "",
        "# Starting values only: the person picks their own language, keyboard and time",
        "# zone, and creates their account, in the first-start setup after installing.",
        "lang en_US.UTF-8",
        "keyboard --xlayouts='us'",
        "timezone Etc/UTC --utc",
        "rootpw --lock",
        "",
        "# Use only the chosen drive, erase it, and let the installer lay it out",
        f"ignoredisk --only-use={disk}",
        "zerombr",
        f"clearpart --all --initlabel --drives={disk}",
        "autopart",
        "",
        "# What to install and the steps that run afterwards (the same ones the standard installer uses)",
        f"%include {DEFAULTS_KS}",
        "",
        # cmdline: Anaconda installs without showing a screen of its own; the Reimei
        # screen stays up and shows the progress. graphical is the fallback.
        # It comes after the include so that it has the last word.
        mode,
        # An install done without Anaconda's screens is treated as a "text" install,
        # and those start to a text login. Reimei is a desktop: start the desktop.
        "xconfig --startxonboot",
        "reboot",
        "",
        "%post",
        "systemctl set-default graphical.target",
        "%end",
        "",
    ])


STAGES = [  # what Anaconda prints, matched to the four steps the Reimei screen shows
    re.compile(r"storage|disklabel|partition|creating .* on /dev|formatting", re.I),
    re.compile(r"deployment|installing software|ostree|container|pulling|layers", re.I),
    re.compile(r"boot ?loader|configuring installed|post-installation setup|network configuration|kernel", re.I),
    re.compile(r"storing configuration|post-installation scripts|installation complete|kickstart", re.I),
]
ANSI = re.compile(r"\x1b\[[0-9;?]*[A-Za-z]")


def read_progress(text):
    """From Anaconda's output: how far along it is (0 to 3) and its latest line."""
    stage, detail = 0, ""
    for raw in text.splitlines():
        line = ANSI.sub("", raw).strip().strip(".").strip()
        if not line or set(line) <= set("=-. "):
            continue
        for number in range(len(STAGES) - 1, stage, -1):
            if STAGES[number].search(line):
                stage = number
                break
        detail = line
    return {"stage": stage, "detail": detail[:160]}


def graphics_accelerated(sysfs="/sys", dri_dirs=("/usr/lib64/dri", "/usr/lib64/gbm")):
    """True when the screen is driven by a graphics driver the web view can draw
    with (Intel and AMD, through the drivers built into Linux). NVIDIA's own
    driver cannot be loaded inside the installer, and its open replacement is
    not dependable enough here, so those PCs are drawn by the processor."""
    drivers = set()
    for link in Path(sysfs).glob("class/drm/card[0-9]*/device/driver"):
        try:
            drivers.add(os.path.basename(os.readlink(link)))
        except OSError:
            pass
    have_mesa = any(any(Path(d).glob("*.so")) for d in dri_dirs if Path(d).is_dir())
    return have_mesa and bool(drivers & {"i915", "xe", "amdgpu"}) and not (drivers - {"i915", "xe", "amdgpu", "nouveau", "simple-framebuffer"})


def secure_boot_on():
    """True when this PC only starts software that it was told to trust. Then it asks at
    its first start to confirm Reimei's key, and the person has to know what to do."""
    def setting(name):
        try:
            return (EFIVARS / name).read_bytes()[4:5]   # the first four bytes are attributes
        except OSError:
            return b""
    return (setting("SecureBoot-8be4df61-93ca-11d2-aa0d-00e098032b8c") == b"\x01"
            and setting("MokSBStateRT-605dab50-e046-4300-abb6-3dd810dd8b23") != b"\x01")


class Installer:
    """Everything the page may ask for. `emit` sends a message back to the page."""

    def __init__(self, emit, finish, disks=None):
        self.emit, self.finish = emit, finish
        self.disks = list_disks() if disks is None else disks
        self.disk = None
        self.installing = False
        self.reported = None

    def poll(self):
        """Called every second while installing: tells the page how far Anaconda is."""
        if not self.installing:
            return
        try:
            text = OUT.read_text(errors="replace")[-20000:] if OUT.exists() else ""
        except OSError:
            text = ""
        message = dict(read_progress(text), type="progress")
        if EXIT.exists():
            self.installing = False
            code = EXIT.read_text().strip()
            if code == "0":
                message = {"type": "done", "secure_boot": SECURE_BOOT.exists()}
            else:
                lines = [ANSI.sub("", line).rstrip() for line in text.splitlines() if line.strip()]
                message = {"type": "failed", "code": code, "lines": lines[-12:]}
        if message != self.reported:
            self.reported = message
            self.emit(message)

    def handle(self, text):
        try:
            message = json.loads(text)
            action = message.get("action")
        except (ValueError, AttributeError):
            return
        if action == "ready":
            READY_FILE.parent.mkdir(parents=True, exist_ok=True)
            READY_FILE.write_text("ready\n")
            self.emit({"type": "state", "disks": self.disks})
        elif action == "install":
            disk, problem = check_answers(message.get("answers"), self.disks)
            if problem:
                self.emit({"type": "result", "ok": False, "error": problem})
                return
            KICKSTART.parent.mkdir(parents=True, exist_ok=True)
            KICKSTART.write_text(kickstart_text(disk))
            KICKSTART.chmod(0o600)
            self.disk = disk
            self.emit({"type": "result", "ok": True})
        elif action == "start":      # the page shows its progress screen; the start script runs Anaconda
            if self.disk and not self.installing and not GO.exists():
                RUN_DIR.mkdir(parents=True, exist_ok=True)
                if secure_boot_on():
                    SECURE_BOOT.write_text("on\n")
                GO.write_text("go\n")
                self.installing = True
        elif action == "fallback":   # the hidden install failed; try again with Anaconda's own screen
            if self.disk and not self.installing:
                KICKSTART.write_text(kickstart_text(self.disk, "graphical"))
                KICKSTART.chmod(0o600)
                FALLBACK.write_text("fallback\n")
                self.finish()
        elif action == "restart":
            if not self.installing:
                subprocess.run(["systemctl", "--no-wall", "reboot"], check=False)
        elif action == "standard":   # the person asked for the standard installer
            if KICKSTART.exists():
                KICKSTART.rename(KICKSTART.with_name("ks.cfg.unused"))
            self.finish()


def selftest():
    disks = list_disks()
    print(json.dumps(disks, indent=1))
    print(kickstart_text(disks[0]["name"] if disks else "sda"))
    return 0


def main(argv):
    if "--selftest" in argv:
        return selftest()

    # Software rendering and no sandbox: this runs as root on a minimal system
    # with whatever graphics driver the installer happened to load.
    os.environ.setdefault("WEBKIT_DISABLE_SANDBOX_THIS_IS_DANGEROUS", "1")
    # Where an Intel or AMD graphics driver is running, the web view draws with it.
    # Anywhere else the processor draws, which is slower but always works.
    if graphics_accelerated():
        print("graphics: drawing with the graphics driver", flush=True)
    else:
        print("graphics: drawing with the processor", flush=True)
        os.environ.setdefault("WEBKIT_DISABLE_DMABUF_RENDERER", "1")
        os.environ.setdefault("WEBKIT_DISABLE_COMPOSITING_MODE", "1")

    import gi
    gi.require_version("Gtk", "4.0")
    gi.require_version("Gdk", "4.0")
    gi.require_version("WebKit", "6.0")
    from gi.repository import Gdk, GLib, Gtk, WebKit

    loop = GLib.MainLoop()
    state = {}

    def emit(message):
        script = "window.ReimeiInstaller && window.ReimeiInstaller.receive(%s);" % json.dumps(message)
        GLib.idle_add(lambda: state["view"].evaluate_javascript(script, -1, None, None, None, None) and False)

    installer = Installer(emit, lambda: GLib.idle_add(loop.quit))
    GLib.timeout_add(1000, lambda: installer.poll() or True)

    manager = WebKit.UserContentManager()
    manager.connect("script-message-received::reimei", lambda _m, value: installer.handle(value.to_string()))
    manager.register_script_message_handler("reimei", None)
    view = WebKit.WebView(user_content_manager=manager)
    background = Gdk.RGBA()
    background.parse("#05080d")
    view.set_background_color(background)
    view.connect("context-menu", lambda *_args: True)
    view.load_uri("file://" + str(PAGE))
    state["view"] = view

    window = Gtk.Window(title="Install Reimei")
    window.set_child(view)
    window.connect("close-request", lambda *_args: loop.quit() or False)
    window.fullscreen()
    window.present()
    loop.run()
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
