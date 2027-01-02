#!/usr/bin/env python3
"""Boot Reimei in QEMU and check what it does.

  tools/test.py selftest   run the self-test program as the first program
  tools/test.py crash      run a program that attacks the kernel; it must be
                           stopped and the home screen must come up after it
  tools/test.py boot       normal start: home screen, then the game, with
                           screenshots in out/

Options: --cpus N (default 4), --cpu MODEL (default IvyBridge, like the test PC),
--mem MiB. Needs qemu-system-x86_64, OVMF and mtools. Exit status 0 = passed.
"""
import argparse, os, pathlib, shutil, socket, subprocess, sys, threading, time, queue

root = pathlib.Path(__file__).resolve().parent.parent
out = root / "out"
apps = root / "target" / "x86_64-unknown-linux-gnu" / "release"
OVMF = ["/usr/share/OVMF/OVMF_CODE_4M.fd", "/usr/share/OVMF/OVMF_CODE.fd", "/usr/share/edk2/ovmf/OVMF_CODE.fd"]
VARS = ["/usr/share/OVMF/OVMF_VARS_4M.fd", "/usr/share/OVMF/OVMF_VARS.fd", "/usr/share/edk2/ovmf/OVMF_VARS.fd"]

ap = argparse.ArgumentParser()
ap.add_argument("mode", choices=["selftest", "crash", "boot"])
ap.add_argument("--cpus", type=int, default=4)
ap.add_argument("--cpu", default="IvyBridge")
ap.add_argument("--mem", type=int, default=2048)
ap.add_argument("--usb", action="store_true", help="USB keyboard and mouse, and no PS/2 controller at all")
ap.add_argument("--no-sound", action="store_true", help="a machine with no sound card")
ap.add_argument("--usb-poll", action="store_true", help="like --usb, but the controller has no interrupt")
ap.add_argument("--res", help="screen size, e.g. 1920x1080")
ap.add_argument("--timeout", type=int, default=240)
args = ap.parse_args()

usb = args.usb or args.usb_poll
tag = f"{args.mode}-{args.cpus}" + ("-usb" if usb else "")
img = out / f"test-{tag}.img"
shutil.copy(out / "reimei.img", img)
auto = {"selftest": "selftest", "crash": "crashtest"}.get(args.mode)
if auto:
    subprocess.run(["mcopy", "-i", f"{img}@@1M", str(apps / auto), "::/REIMEI/APPS/AUTORUN.ELF"], check=True)
code = next(p for p in OVMF if os.path.exists(p))
vars_ = out / f"vars-{tag}.fd"
shutil.copy(next(p for p in VARS if os.path.exists(p)), vars_)
mon = out / f"mon-{tag}.sock"
if mon.exists():
    mon.unlink()

qemu = subprocess.Popen(
    ["qemu-system-x86_64", "-machine", "q35,i8042=off" if usb else "q35", "-cpu", args.cpu, "-smp", str(args.cpus), "-m", str(args.mem),
     "-drive", f"if=pflash,format=raw,readonly=on,file={code}", "-drive", f"if=pflash,format=raw,file={vars_}",
     "-drive", f"format=raw,file={img}", "-serial", "stdio", "-display", "none", "-no-reboot",
     "-monitor", f"unix:{mon},server,nowait"]
    # The kernel writes the first program's exit code to port 0xF4. Only the
    # self-test wants the emulator to close on that.
    + (["-device", "qemu-xhci" if args.usb_poll else "nec-usb-xhci,msi=on,msix=off", "-device", "usb-kbd,id=kbd0", "-device", "usb-mouse"] if usb else [])
    + (["-vga", "none", "-device", "VGA,xres={},yres={}".format(*args.res.split("x"))] if args.res else [])
    + (["-audiodev", f"wav,id=snd,path={out}/sound-{tag}.wav", "-device", "intel-hda" + (",msi=off" if args.usb_poll else ""), "-device", "hda-output,audiodev=snd"] if not args.no_sound else [])
    + (["-device", "isa-debug-exit,iobase=0xf4,iosize=0x04"] if args.mode == "selftest" else []),
    stdout=subprocess.PIPE, stderr=subprocess.DEVNULL, text=True, errors="replace")
lines = queue.Queue()
threading.Thread(target=lambda: [lines.put(l.rstrip()) for l in qemu.stdout] + [lines.put(None)], daemon=True).start()

def monitor(cmd):
    s = socket.socket(socket.AF_UNIX)
    s.connect(str(mon))
    time.sleep(0.2)
    s.sendall((cmd + "\n").encode())
    time.sleep(0.5)
    s.close()

def shot(name):
    ppm = out / f"{name}.ppm"
    monitor(f"screendump {ppm}")
    time.sleep(0.5)
    try:
        from PIL import Image
        Image.open(ppm).save(out / f"{name}.png")
        ppm.unlink()
    except Exception as e:  # the picture is a convenience, not part of the test
        print("  (no png:", e, ")")

log = []
def wait_for(text, limit):
    end = time.time() + limit
    while time.time() < end:
        try:
            l = lines.get(timeout=1)
        except queue.Empty:
            continue
        if l is None:
            return False
        if "Reimei" in l or l.startswith("[") or "REIMEI" in l or log:
            print(l)
            log.append(l)
        if text in l:
            return True
    print(f"TIMEOUT waiting for: {text}")
    return False

ok = False
try:
    if args.mode == "selftest":
        if wait_for("SELFTEST press-key", args.timeout):
            monitor("sendkey ret")
            wait_for("REIMEI-EXIT", 60)
        ok = any("SELFTEST PASS" in l for l in log) and any("REIMEI-EXIT code=0" in l for l in log) \
            and not any("FAILED" in l or "PANIC" in l for l in log)
        if ok and not args.no_sound:
            # The emulator recorded what the sound card played: it must be the
            # self-test's half second of a 440 Hz tone, with no gaps or clicks.
            import struct, wave
            qemu.kill(); qemu.wait()
            w = wave.open(f"{out}/sound-{tag}.wav")
            d = struct.unpack(f"<{w.getnframes() * 2}h", w.readframes(w.getnframes()))[::2]
            loud = [i for i, v in enumerate(d) if abs(v) > 1000]
            seg = d[loud[0]:loud[-1] + 1] if loud else []
            up = [i for i in range(1, len(seg)) if seg[i - 1] < 0 <= seg[i]]
            gaps = [b - a for a, b in zip(up, up[1:])]
            secs, period = len(seg) / w.getframerate(), w.getframerate() / 440
            ok = bool(gaps) and 0.45 < secs < 0.55 and all(abs(g - period) < 2 for g in gaps)
            print(f"recorded sound: {secs:.3f} s, {len(up) / secs if secs else 0:.0f} Hz, {'clean' if ok else 'WRONG'}")
    elif args.mode == "crash":
        wait_for("home: ready", args.timeout)
        ok = any("REIMEI-FAULT app=autorun vector=14" in l for l in log) and any("home: ready" in l for l in log) \
            and not any("NOT STOPPED" in l or "PANIC" in l for l in log)
    else:
        if wait_for("home: ready", args.timeout):
            time.sleep(1)
            shot(f"home-{tag}")
            monitor("sendkey tab")
            time.sleep(1.5)
            shot(f"this-pc-{tag}")
            monitor("sendkey tab")
            monitor("sendkey ret")
            if wait_for("daybreak: ready", 60):
                time.sleep(1.5)
                shot(f"daybreak-{tag}")
                for k in ["w", "right", "w", "d"]:
                    monitor(f"sendkey {k} 300")
                time.sleep(4)
                monitor("sendkey f12")
                ok = wait_for("home: ready", 60) and not any("PANIC" in l or "FAULT" in l for l in log)
                if ok and usb:
                    # Pull the keyboard out and plug another one in.
                    monitor("device_del kbd0")
                    ok = wait_for("unplugged", 20)
                    monitor("device_add usb-kbd,id=kbd1")
                    ok = ok and wait_for("usb: keyboard", 20)
                    monitor("sendkey ret")
                    ok = ok and wait_for("daybreak: ready", 60)
finally:
    qemu.kill()
print(f"{tag}: {'PASSED' if ok else 'FAILED'}")
sys.exit(0 if ok else 1)
