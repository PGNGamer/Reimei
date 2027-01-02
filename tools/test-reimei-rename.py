#!/usr/bin/python3
"""Checks that a PC from when Reimei's file names began with "nokaze" keeps its
Windows programs, menu entries and settings. Works in a temporary folder.

    python3 tools/test-reimei-rename.py
"""
import os
import struct
import subprocess
import sys
import tempfile
from pathlib import Path

LIBEXEC = Path(__file__).resolve().parent.parent / "system_files/usr/libexec"
checks = 0


def check(condition, what):
    global checks
    checks += 1
    if not condition:
        print("FAILED:", what)
        sys.exit(1)


def write(path, text=""):
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_bytes(text) if isinstance(text, bytes) else path.write_text(text)


def shortcut(target):
    """A Windows .lnk file that points at `target`, such as C:\\App\\app.exe."""
    path = target.encode() + b"\0"
    info = struct.pack("<7I", 28 + len(path) + 1, 28, 1, 0, 28, 0, 28 + len(path)) + path + b"\0"
    return struct.pack("<I", 0x4C) + bytes(16) + struct.pack("<I", 0x02) + bytes(52) + info


def run(script, home, **env):
    # Copies, because the scripts get their permissions in the image build
    bin_ = home.parent / "bin"
    bin_.mkdir(exist_ok=True)
    for name in ("reimei-rename", "reimei-windows-shortcuts", "reimei-first-boot-apps"):
        (bin_ / name).write_bytes((LIBEXEC / name).read_bytes())
        (bin_ / name).chmod(0o755)
    return subprocess.run([bin_ / script], env={"PATH": os.environ["PATH"], "HOME": str(home), **env},
                          capture_output=True, text=True)


def old_pc(home):
    games = home / "Games/nokaze-windows"
    write(games / ".nokaze-ready")
    write(games / "drive_c/App/app.exe", "program")
    write(games / "drive_c/users/steamuser/Desktop/My App.lnk", shortcut("C:\\App\\app.exe"))
    lnk = games / "drive_c/users/steamuser/Desktop/My App.lnk"
    write(home / ".local/share/applications/nokaze-win-0123456789ab.desktop",
          f'[Desktop Entry]\nName=My App\nExec=nokaze-run-exe --shortcut "{lnk}"\n')
    write(home / ".local/share/icons/nokaze-windows/nokaze-win-0123456789ab.png", "icon")
    write(home / ".config/nokaze/setup-done", "done\n")
    write(home / ".config/mimeapps.list", "[Default Applications]\napplication/x-msi=nokaze-run-exe.desktop\ntext/plain=org.kde.kate.desktop\n")
    write(home / ".config/plasma-org.kde.plasma.desktop-appletsrc",
          "launchers=applications:nokaze-windows-install.desktop,applications:firefox.desktop\n")


def names_left(home):
    return [str(p.relative_to(home)) for p in home.rglob("*") if "nokaze" in p.name]


with tempfile.TemporaryDirectory() as tmp:
    home = Path(tmp) / "home"
    old_pc(home)
    for again in range(2):      # the second time there is nothing left to do
        done = run("reimei-rename", home)
        check(done.returncode == 0 and not done.stderr, "it ends well: " + done.stderr)
        new = home / "Games/reimei-windows"
        check((new / "drive_c/App/app.exe").read_text() == "program", "the Windows programs moved")
        check((new / ".reimei-ready").is_file(), "the Windows runtime is not downloaded again")
        check((home / ".config/reimei/setup-done").read_text() == "done\n", "setup does not come back")
        check("application/x-msi=reimei-run-exe.desktop" in (home / ".config/mimeapps.list").read_text(), "the open-with choice")
        check("text/plain=org.kde.kate.desktop" in (home / ".config/mimeapps.list").read_text(), "other choices stay")
        check("applications:reimei-windows-install.desktop,applications:firefox.desktop"
              in (home / ".config/plasma-org.kde.plasma.desktop-appletsrc").read_text(), "the taskbar pin")
        entries = list((home / ".local/share/applications").glob("reimei-win-*.desktop"))
        check(len(entries) == 1, "one menu entry for the one program")
        text = entries[0].read_text()
        check("Name=My App" in text and "Exec=reimei-run-exe --shortcut" in text and str(new) in text, "the entry starts it")
        check(names_left(home) == [], f"nothing keeps the old name: {names_left(home)}")

    # Stopped right after the folder moved: the next start finishes the rest
    home = Path(tmp) / "stopped"
    old_pc(home)
    (home / "Games/nokaze-windows").rename(home / "Games/reimei-windows")
    run("reimei-rename", home)
    check(names_left(home) == [] and len(list((home / ".local/share/applications").glob("reimei-win-*"))) == 1, "a half-finished move is finished")

    # Both folders there: neither is touched
    home = Path(tmp) / "both"
    old_pc(home)
    write(home / "Games/reimei-windows/drive_c/new.txt", "new")
    run("reimei-rename", home)
    check((home / "Games/nokaze-windows/drive_c/App/app.exe").is_file(), "the old folder is kept")
    check((home / "Games/reimei-windows/drive_c/new.txt").read_text() == "new", "the new folder is kept")
    check((home / ".local/share/applications/nokaze-win-0123456789ab.desktop").is_file(), "its entries are kept")

    # A new PC: nothing is made
    home = Path(tmp) / "fresh"
    home.mkdir()
    check(run("reimei-rename", home).returncode == 0 and not list(home.iterdir()), "nothing happens on a new PC")

    # The apps of the first start are not installed a second time
    state = Path(tmp) / "var/reimei"
    write(Path(tmp) / "var/nokaze/first-boot-apps.done", "finished: then\n")
    done = run("reimei-first-boot-apps", home, REIMEI_STATE_DIR=str(state))
    check(done.returncode == 0 and "already installed" in done.stdout, "first-start apps: " + done.stdout + done.stderr)
    check((state / "first-boot-apps.done").read_text() == "finished: then\n" and not (Path(tmp) / "var/nokaze").exists(), "their marker moved")

print(f"All {checks} checks passed")
