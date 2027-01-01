#!/usr/bin/env python3
"""Packs the files of a Reimei installer into download parts for the USB Creator.

The USB Creator does what Rufus does in "ISO mode": it formats a drive as FAT32
and copies the installer's files onto it. So that the app needs no ISO reader,
the files are published ready to copy:

    <name>.part00, .part01 ...  every file's bytes, one after another, cut into
                                pieces small enough for a GitHub release (2 GB limit)
    <manifest>.json             the list of files in that order, with sizes, and
                                the size and SHA-256 of every part

Usage:
    pack-usb.py --tree DIR --out DIR --name PREFIX --manifest FILE.json
                [--variant V] [--image NAME] [--replace-label OLD]
                [--part-size BYTES] [--delete-source]

--replace-label OLD   the ISO's volume label. The boot menu finds the installer
                      by that label; a FAT32 label is at most 11 characters, so
                      every mention in the boot files is changed to LABEL below.
"""
import argparse
import hashlib
import json
import os
import sys
import time

LABEL = "REIMEI"
FAT_MAX_FILE = 4 * 1024**3 - 1
BAD_CHARS = set('<>:"|?*\\')
TEXT_SUFFIXES = (".cfg", ".conf", ".ks", ".txt", ".treeinfo", ".discinfo")


def list_files(tree):
    """Every regular file under tree, as (relative path with /, full path), sorted."""
    found, skipped = [], []
    for base, dirs, names in os.walk(tree):
        dirs.sort()
        for name in sorted(names):
            full = os.path.join(base, name)
            rel = os.path.relpath(full, tree).replace(os.sep, "/")
            if os.path.islink(full) or not os.path.isfile(full):
                skipped.append(rel)
                continue
            found.append((rel, full))
    return found, skipped


def check_names(files):
    """FAT32 cannot hold some names, or two names that differ only in case."""
    problems, seen = [], {}
    for rel, full in files:
        for piece in rel.split("/"):
            if BAD_CHARS & set(piece) or piece.endswith((" ", ".")) or any(ord(c) < 32 for c in piece):
                problems.append(f"name FAT32 cannot hold: {rel}")
                break
        if os.path.getsize(full) > FAT_MAX_FILE:
            problems.append(f"file over 4 GB, too large for FAT32: {rel}")
        low = rel.lower()
        if low in seen:
            problems.append(f"two names that differ only in case: {seen[low]} and {rel}")
        seen[low] = rel
    return problems


def replace_label(files, old):
    """Changes the old volume label to LABEL in the small text files of the boot menu."""
    changed = []
    variants = {old, old.replace(" ", "\\x20")}
    for rel, full in files:
        if not rel.lower().endswith(TEXT_SUFFIXES) and not rel.startswith("."):
            continue
        if os.path.getsize(full) > 1024 * 1024:
            continue
        with open(full, "rb") as f:
            data = f.read()
        new = data
        for v in variants:
            new = new.replace(v.encode(), LABEL.encode())
        if new != data:
            os.chmod(full, 0o644)
            with open(full, "wb") as f:
                f.write(new)
            changed.append(rel)
    return changed


class PartWriter:
    """Writes one long stream into numbered files of at most part_size bytes."""

    def __init__(self, out, name, part_size):
        self.out, self.name, self.part_size = out, name, part_size
        self.parts, self.f, self.h, self.written = [], None, None, 0

    def _open(self):
        part = f"{self.name}.part{len(self.parts):02d}"
        self.f = open(os.path.join(self.out, part), "wb")
        self.h, self.written, self.current = hashlib.sha256(), 0, part

    def _close(self):
        if self.f:
            self.f.close()
            self.parts.append({"name": self.current, "size": self.written, "sha256": self.h.hexdigest()})
            self.f = None

    def write(self, data):
        view = memoryview(data)
        while len(view):
            if self.f is None:
                self._open()
            room = self.part_size - self.written
            piece = view[:room]
            self.f.write(piece)
            self.h.update(piece)
            self.written += len(piece)
            view = view[len(piece):]
            if self.written == self.part_size:
                self._close()

    def finish(self):
        self._close()
        return self.parts


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--tree", required=True)
    ap.add_argument("--out", required=True)
    ap.add_argument("--name", required=True)
    ap.add_argument("--manifest", required=True)
    ap.add_argument("--variant", default="")
    ap.add_argument("--image", default="")
    ap.add_argument("--replace-label", default="")
    ap.add_argument("--part-size", type=int, default=1900 * 1024 * 1024)
    ap.add_argument("--delete-source", action="store_true")
    a = ap.parse_args()

    files, skipped = list_files(a.tree)
    if not files:
        sys.exit("no files found in " + a.tree)
    problems = check_names(files)
    if problems:
        sys.exit("cannot be put on a FAT32 drive:\n  " + "\n  ".join(problems))
    if not any(rel.lower() == "efi/boot/bootx64.efi" for rel, _ in files):
        sys.exit("EFI/BOOT/BOOTX64.EFI is missing: a drive made from this would not start")

    changed = replace_label(files, a.replace_label) if a.replace_label else []
    if a.replace_label and not changed:
        sys.exit(f"the label {a.replace_label!r} was not found in any boot file: the boot menu would not find the drive")

    os.makedirs(a.out, exist_ok=True)
    writer = PartWriter(a.out, a.name, a.part_size)
    listed, total = [], 0
    for rel, full in files:
        size = 0
        with open(full, "rb") as f:
            while True:
                block = f.read(4 * 1024 * 1024)
                if not block:
                    break
                writer.write(block)
                size += len(block)
        listed.append({"path": rel, "size": size})
        total += size
        if a.delete_source:
            os.chmod(os.path.dirname(full), 0o755)
            os.remove(full)
    parts = writer.finish()

    manifest = {
        "format": 1,
        "variant": a.variant,
        "image": a.image,
        "built": time.strftime("%Y-%m-%dT%H:%M:%SZ", time.gmtime()),
        "label": LABEL,
        "total_bytes": total,
        "parts": parts,
        "files": listed,
    }
    with open(os.path.join(a.out, a.manifest), "w") as f:
        json.dump(manifest, f, indent=1)

    print(f"{len(listed)} files, {total} bytes, {len(parts)} parts")
    print("label changed in: " + (", ".join(changed) or "nothing"))
    if skipped:
        print(f"left out ({len(skipped)} links or special files): " + ", ".join(skipped[:10]))


if __name__ == "__main__":
    main()
