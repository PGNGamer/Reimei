#!/bin/sh
# Run the built image in a window with QEMU, set up like the test PC
# (4 processor threads, an Ivy Bridge processor). F12 leaves a game.
#   ./run.sh [extra qemu options]
set -eu
cd "$(dirname "$0")"
[ -f out/reimei.img ] || ./build.sh
for d in /usr/share/OVMF /usr/share/edk2/ovmf /usr/share/edk2/x64; do
    for n in OVMF_CODE_4M.fd OVMF_CODE.fd OVMF_CODE.4m.fd; do
        [ -f "$d/$n" ] && code="$d/$n"
    done
done
[ -n "${code:-}" ] || { echo "OVMF (UEFI firmware for QEMU) not found"; exit 1; }
accel=tcg; cpu=IvyBridge
[ -w /dev/kvm ] && accel=kvm && cpu=host
exec qemu-system-x86_64 -machine q35,accel=$accel -cpu $cpu -smp 4 -m 2048 \
    -drive if=pflash,format=raw,readonly=on,file="$code" \
    -drive format=raw,file=out/reimei.img -serial stdio "$@"
