#!/bin/sh
# Build the kernel and its programs, and a disk image that boots on a UEFI PC.
#   ./build.sh        ->  out/reimei.img   (write to a USB stick, or run with ./run.sh)
# Needs: Rust (the version in rust-toolchain.toml), mtools, sfdisk.
set -eu
cd "$(dirname "$0")"
cargo build --release -p reimei-core --target x86_64-unknown-uefi
cargo build --release -p home -p daybreak -p selftest --target x86_64-unknown-linux-gnu
bin=target/x86_64-unknown-uefi/release
apps=target/x86_64-unknown-linux-gnu/release
mkdir -p out
img=out/reimei.img
rm -f "$img"
truncate -s 64M "$img"
printf 'label: gpt\nstart=2048, size=126976, type=U, name=REIMEI\n' | sfdisk --quiet "$img"
part="$img@@1M"
mformat -i "$part" -F -T 126976 -v REIMEI ::
mmd -i "$part" ::/EFI ::/EFI/BOOT ::/REIMEI ::/REIMEI/APPS
mcopy -i "$part" $bin/reimei-core.efi ::/EFI/BOOT/BOOTX64.EFI
mcopy -i "$part" $apps/home ::/REIMEI/APPS/HOME.ELF
mcopy -i "$part" $apps/daybreak ::/REIMEI/APPS/DAYBREAK.ELF
echo "built $img"
