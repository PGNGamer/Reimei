#!/usr/bin/python3
"""Checks the parts of Reimei Files that touch your files: copy, move, Trash,
archives and the drive list. Works in a temporary folder and needs no window.

    python3 tools/test-reimei-files.py
"""
import importlib.machinery
import importlib.util
import json
import os
import sys
import tempfile
import threading
import types
import zipfile

HERE = os.path.dirname(os.path.abspath(__file__))
loader = importlib.machinery.SourceFileLoader("reimei_files", os.path.join(HERE, "..", "system_files/usr/bin/reimei-files"))
sys.dont_write_bytecode = True
files = importlib.util.module_from_spec(importlib.util.spec_from_loader("reimei_files", loader))
loader.exec_module(files)

checks = 0


def check(condition, what):
    global checks
    checks += 1
    if not condition:
        print("FAILED:", what)
        sys.exit(1)


def write(path, text="x"):
    os.makedirs(os.path.dirname(path), exist_ok=True)
    with open(path, "w") as f:
        f.write(text)


def read(path):
    with open(path) as f:
        return f.read()


with tempfile.TemporaryDirectory() as top:
    os.environ["HOME"] = top
    os.environ["XDG_DATA_HOME"] = os.path.join(top, "data")
    a, b = os.path.join(top, "a"), os.path.join(top, "b")
    write(f"{a}/one.txt", "one")
    write(f"{a}/folder/inside.txt", "inside")
    write(f"{a}/folder/deep/er.txt", "deeper")
    os.symlink("one.txt", f"{a}/link")
    os.makedirs(b)

    # names
    check(files.unique_name(a, "new.txt") == "new.txt", "a free name is kept")
    check(files.unique_name(a, "one.txt") == "one (2).txt", "a taken name gets a number")
    write(f"{a}/one (2).txt")
    check(files.unique_name(a, "one.txt") == "one (3).txt", "numbers count up")
    check(files.unique_name(a, "folder") == "folder (2)", "folders get a number too")
    os.unlink(f"{a}/one (2).txt")
    check(files.name_problem("ok.txt") is None and files.name_problem("a/b") and files.name_problem("..") and files.name_problem(" "), "bad names are refused")

    # listing
    listing = {item["n"]: item for item in files.list_folder(a)}
    check(listing["folder"].get("d") == 1 and listing["one.txt"]["s"] == 3 and listing["link"].get("l") == 1, "a folder is listed")

    # copy
    done = files.Transfer([f"{a}/one.txt", f"{a}/folder", f"{a}/link"], b, False).run()
    check(not done["failed"] and read(f"{b}/folder/deep/er.txt") == "deeper" and os.path.islink(f"{b}/link"), "copy files, a folder and a link")
    check(os.path.exists(f"{a}/one.txt"), "a copy leaves the original")

    # conflicts
    check(files.conflicts([f"{a}/one.txt", f"{a}/folder"], b) == ["one.txt", "folder"], "taken names are found")
    check(files.conflicts([f"{a}/one.txt"], a) == [], "copying within a folder is not a conflict")
    write(f"{a}/one.txt", "newer")
    files.Transfer([f"{a}/one.txt"], b, False, "skip").run()
    check(read(f"{b}/one.txt") == "one", "skip keeps what is there")
    files.Transfer([f"{a}/one.txt"], b, False, "both").run()
    check(read(f"{b}/one.txt") == "one" and read(f"{b}/one (2).txt") == "newer", "keep both")
    write(f"{a}/folder/added.txt", "added")
    write(f"{b}/folder/only-here.txt", "stays")
    files.Transfer([f"{a}/one.txt", f"{a}/folder"], b, False, "replace").run()
    check(read(f"{b}/one.txt") == "newer" and read(f"{b}/folder/added.txt") == "added" and read(f"{b}/folder/only-here.txt") == "stays", "replace joins folders")
    files.Transfer([f"{a}/one.txt"], a, False).run()
    check(read(f"{a}/one (2).txt") == "newer", "a copy into the same folder gets a number")

    # things that must not happen
    done = files.Transfer([f"{a}/folder"], f"{a}/folder/deep", False).run()
    check(done["failed"] and not os.path.exists(f"{a}/folder/deep/folder"), "a folder is not copied into itself")
    done = files.Transfer([f"{a}/folder"], f"{a}/folder", True).run()
    check(done["failed"] and os.path.exists(f"{a}/folder/inside.txt"), "a folder is not moved into itself")
    done = files.Transfer([f"{a}/one.txt"], a, True).run()
    check(read(f"{a}/one.txt") == "newer", "a move onto itself changes nothing")

    # move
    done = files.Transfer([f"{a}/one (2).txt"], b, True).run()
    check(not done["failed"] and not os.path.exists(f"{a}/one (2).txt") and read(f"{b}/one (2).txt") == "newer", "move replaces nothing by default")
    write(f"{a}/m/x.txt", "from a")
    write(f"{b}/m/y.txt", "from b")
    done = files.Transfer([f"{a}/m"], b, True, "replace").run()
    check(not done["failed"] and not os.path.exists(f"{a}/m") and read(f"{b}/m/x.txt") == "from a" and read(f"{b}/m/y.txt") == "from b", "move joins folders and removes the source")

    # cancel: nothing half-written is left, and the source is untouched
    write(f"{a}/big.bin", "z" * (3 * files.CHUNK))
    job = files.Transfer([f"{a}/big.bin"], b, True, "both", lambda *_: job.cancel.set())
    done = job.run()
    check(done["cancelled"] and not os.path.exists(f"{b}/big.bin") and os.path.getsize(f"{a}/big.bin") == 3 * files.CHUNK, "cancel leaves no half file")

    # a folder that cannot be read fully is never deleted by a move
    write(f"{a}/partly/ok.txt")
    write(f"{a}/partly/locked/secret.txt")
    os.chmod(f"{a}/partly/locked", 0)
    other = os.path.join(top, "b", "m")
    real_rename = os.rename
    os.rename = lambda *_: (_ for _ in ()).throw(OSError(18, "cross-device"))  # pretend it is another drive
    try:
        done = files.Transfer([f"{a}/partly"], other, True).run()
    finally:
        os.rename = real_rename
        if os.path.exists(f"{a}/partly/locked"):
            os.chmod(f"{a}/partly/locked", 0o700)
    if os.getuid() != 0:
        check(done["failed"] and os.path.exists(f"{a}/partly/locked/secret.txt"), "a move that could not copy everything keeps the source")

    # trash: list, restore, delete
    trash = os.path.join(top, "data", "Trash")
    write(f"{trash}/files/gone.txt", "gone")
    write(f"{trash}/info/gone.txt.trashinfo", f"[Trash Info]\nPath={a.replace(' ', '%20')}/was%20here.txt\nDeletionDate=2027-01-01T10:00:00\n")
    write(f"{trash}/files/other", "o")
    items = files.trash_list()
    gone = next(item for item in items if item["key"].endswith("/gone.txt"))
    check(gone["n"] == "was here.txt" and gone["from"] == f"{a}/was here.txt" and gone["m"] > 0, "the Trash is read")
    check(files.trash_entry(f"{a}/one.txt") == (None, None) and files.trash_entry(f"{trash}/files/../../../a/one.txt") == (None, None), "only things in the Trash count as trash")
    done = files.trash_restore([gone["key"]])
    check(done["done"] == [f"{a}/was here.txt"] and read(f"{a}/was here.txt") == "gone" and not os.path.exists(f"{trash}/info/gone.txt.trashinfo"), "restore puts it back")
    files.trash_delete([f"{a}/one.txt"])
    check(os.path.exists(f"{a}/one.txt"), "deleting from the Trash cannot touch other files")
    files.trash_delete(None)
    check(os.listdir(f"{trash}/files") == [], "empty the Trash")

    # archives
    packed = files.compress([f"{a}/folder", f"{a}/one.txt"])
    check(packed == f"{a}/a.zip" and set(zipfile.ZipFile(packed).namelist()) >= {"folder/inside.txt", "folder/deep/er.txt", "one.txt"}, "make a zip")
    out = files.extract(packed)
    check(out == f"{a}/a" and read(f"{out}/folder/deep/er.txt") == "deeper", "unpack a zip")
    with zipfile.ZipFile(f"{a}/evil.zip", "w") as z:
        z.writestr("../../escaped.txt", "no")
    files.extract(f"{a}/evil.zip")
    check(not os.path.exists(os.path.join(top, "escaped.txt")), "an archive cannot write outside its folder")

    # search and sizes
    found = []
    files.search(a, "ER.T", False, threading.Event(), lambda batch, state: found.extend(batch))
    check(any(item["p"] == f"{a}/folder/deep/er.txt" for item in found), "search finds names in folders inside")
    sizes = []
    files.measure([f"{a}/folder"], threading.Event(), lambda total, count, finished: sizes.append((total, count, finished)))
    check(sizes[-1] == (len("inside") + len("deeper") + len("added"), 3, True), "folder size")

    # drives, from an example of what lsblk prints
    LSBLK = {"blockdevices": [
        {"name": "nvme0n1", "path": "/dev/nvme0n1", "size": 500107862016, "type": "disk", "rm": False, "hotplug": False, "tran": "nvme", "children": [
            {"name": "nvme0n1p1", "path": "/dev/nvme0n1p1", "size": 629145600, "fstype": "vfat", "mountpoints": ["/boot/efi"], "type": "part", "parttype": "c12a7328-f81f-11d2-ba4b-00a0c93ec93b"},
            {"name": "nvme0n1p2", "path": "/dev/nvme0n1p2", "size": 1073741824, "fstype": "ext4", "mountpoints": ["/boot"], "type": "part"},
            {"name": "nvme0n1p3", "path": "/dev/nvme0n1p3", "size": 498000000000, "fstype": "btrfs", "mountpoints": ["/var/home", "/var", "/sysroot", "/etc"], "type": "part"}]},
        {"name": "sda", "path": "/dev/sda", "size": 1000204886016, "type": "disk", "rm": False, "hotplug": False, "tran": "sata", "children": [
            {"name": "sda1", "path": "/dev/sda1", "label": "Games", "size": 1000203837440, "fstype": "ntfs", "mountpoints": [None], "type": "part"}]},
        {"name": "sdb", "path": "/dev/sdb", "size": 31000000000, "type": "disk", "rm": True, "hotplug": True, "tran": "usb", "children": [
            {"name": "sdb1", "path": "/dev/sdb1", "label": None, "size": 30999000000, "fstype": "exfat", "mountpoints": ["/run/media/you/3A1B"], "type": "part"}]},
        {"name": "zram0", "path": "/dev/zram0", "size": 8000000000, "fstype": "swap", "mountpoints": ["[SWAP]"], "type": "disk"},
        {"name": "loop0", "path": "/dev/loop0", "size": 100000, "fstype": "squashfs", "mountpoints": ["/snap/x"], "type": "loop"},
        {"name": "loop1", "path": "/dev/loop1", "label": "SETUP", "size": 700000000, "fstype": "iso9660", "mountpoints": ["/run/media/you/SETUP"], "type": "loop"},
        {"name": "sdc", "path": "/dev/sdc", "size": 16000000000, "type": "disk", "rm": True, "tran": "usb", "children": [
            {"name": "sdc1", "path": "/dev/sdc1", "size": 15999000000, "fstype": "BitLocker", "mountpoints": [None], "type": "part"}]},
        {"name": "sdd", "path": "/dev/sdd", "size": 16000000000, "type": "disk", "rm": True, "tran": "usb", "children": [
            {"name": "sdd1", "path": "/dev/sdd1", "size": 15999000000, "fstype": "BitLocker", "mountpoints": [None], "type": "part", "children": [
                {"name": "bitlk-1", "path": "/dev/mapper/bitlk-1", "label": "Work", "size": 15998000000, "fstype": "ntfs", "mountpoints": ["/run/media/you/Work"], "type": "crypt"}]}]}]}
    fake = lambda *_a, **_k: types.SimpleNamespace(stdout=json.dumps(LSBLK), stderr="", returncode=0)
    found = files.drives(run=fake, usage=lambda path: {"total": 100, "free": 40})
    check([d["device"] for d in found] == ["", "/dev/sda1", "/dev/sdb1", "/dev/loop1", "/dev/sdc1", "/dev/mapper/bitlk-1"], "only the system drive and drives that hold files are listed")
    check(found[1]["name"] == "Games" and found[1]["path"] == "" and not found[1]["removable"], "an internal drive that is not open yet")
    check(found[2]["name"] == "31 GB USB drive" and found[2]["removable"] and found[2]["disk"] == "/dev/sdb" and found[2]["free"] == 40, "a USB stick")

    ran = []
    def udisks(command, **_k):
        ran.append(command)
        return types.SimpleNamespace(stdout="Mounted /dev/sda1 at /run/media/you/Games.\n", stderr="", returncode=0)
    check(files.drive_action("mount", "/dev/sda1", found, run=udisks) == {"path": "/run/media/you/Games"}, "mount says where the drive opened")
    files.drive_action("eject", "/dev/sdb1", found, run=udisks)
    check(ran[-2:] == [["udisksctl", "unmount", "-b", "/dev/sdb1"], ["udisksctl", "power-off", "-b", "/dev/sdb"]], "eject unmounts, then powers the stick off")
    check(found[3]["name"] == "SETUP" and found[3]["removable"], "a disc image that was opened as a drive")
    files.drive_action("eject", "/dev/mapper/bitlk-1", found, run=udisks)
    check(ran[-3:] == [["udisksctl", "unmount", "-b", "/dev/mapper/bitlk-1"], ["udisksctl", "lock", "-b", "/dev/sdd1"], ["udisksctl", "power-off", "-b", "/dev/sdd"]], "eject locks a BitLocker drive again")

    keys = []
    def bitlocker(typed, works):
        def run(command, **more):
            if command[0] == "kdialog":
                return types.SimpleNamespace(stdout=(typed or "") + "\n", stderr="", returncode=0 if typed else 1)
            if command[1] == "unlock":
                keys.append((command[3], os.pread(more["pass_fds"][0], 100, 0).decode()))
                return types.SimpleNamespace(stdout="Unlocked /dev/sdc1 as /dev/dm-3.\n" if works else "", stderr="", returncode=0 if works else 1)
            return types.SimpleNamespace(stdout=f"Mounted {command[3]} at /run/media/you/Work.\n", stderr="", returncode=0)
        return run
    check(files.drive_action("mount", "/dev/sdc1", found, run=bitlocker("secret 1", True)) == {"path": "/run/media/you/Work"} and keys == [("/dev/sdc1", "secret 1")], "a BitLocker drive opens with its password")
    check("error" in files.drive_action("mount", "/dev/sdc1", found, run=bitlocker("wrong", False)), "a wrong BitLocker password says so")
    check(files.drive_action("mount", "/dev/sdc1", found, run=bitlocker("", True)) == {"path": ""}, "Cancel leaves a BitLocker drive locked")
    check("error" in files.drive_action("mount", "/dev/sdz9", found, run=udisks) and "error" in files.drive_action("mount", "/dev/sda1; rm -rf /", found, run=udisks), "unknown drives are refused")

print(f"All {checks} checks passed.")
