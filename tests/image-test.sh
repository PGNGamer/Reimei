#!/bin/bash
# Installs a Reimei image into a virtual PC, starts it, and checks it from the
# inside.
#
#   tests/image-test.sh IMAGE
#       A new PC. Installs IMAGE onto an empty virtual drive the way a real
#       install does, starts it, checks the system, creates an account, signs
#       in and checks the desktop.
#
#   tests/image-test.sh --from OLD IMAGE
#       A PC that is already in use. Installs OLD, creates an account, a
#       document and an app, then lets the PC update itself to IMAGE exactly as
#       an installed PC does (same update address, new content), restarts, and
#       checks that the account, the files and the app are still there and that
#       the new system runs. OLD may be the version published now, or one of the
#       earlier, Bazzite-based ones (the last is 20270102-71d9d8e): that is how a
#       PC that was off for a while is proven to survive the move to Reimei's own
#       base.
#
#   tests/image-test.sh --iso INSTALLER.iso
#       The installer. Starts the ISO as a person would, goes through Reimei's
#       installer screens with the keyboard, installs onto an empty virtual
#       drive, starts the installed PC and checks it like a new PC.
#
# Pictures of the screen are saved in the work folder (screens/) and printed
# into the log as text, so a build log alone shows what the PC showed.
# Needs a Linux machine with KVM, podman and sudo. Used by the build workflow.

set -euo pipefail

HERE="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"

FROM="" ISO=""
if [[ "${1:-}" == "--from" ]]; then
    FROM="${2:?--from needs the image to start from}"
    shift 2
elif [[ "${1:-}" == "--iso" ]]; then
    ISO="$(realpath "${2:?--iso needs the installer ISO file}")"
    shift 2
fi
if [[ -n "${ISO}" ]]; then
    IMAGE="${ISO}"
else
    IMAGE="${1:?Usage: image-test.sh [--from OLD_IMAGE] IMAGE   or   image-test.sh --iso INSTALLER.iso}"
fi

WORK="${IMAGE_TEST_DIR:-$(mktemp -d /var/tmp/reimei-image-test.XXXXXX)}"
# Where installed PCs fetch their updates from
UPDATE_ADDRESS="${UPDATE_ADDRESS:-ghcr.io/pgngamer/reimei:latest}"
GRAPHICS="${GRAPHICS:-amd-intel}"
SSH_PORT="${SSH_PORT:-2222}"
REGISTRY_PORT="${REGISTRY_PORT:-5000}"
DISK="${WORK}/disk.raw"
SERIAL="${WORK}/serial.log"
# What the installer's screens say about themselves (installer/ui/start)
TEST_USER=tester
failed=0

mkdir -p "${WORK}/screens"
echo "Image test in ${WORK}: ${FROM:+from ${FROM} to }${IMAGE}"

### Tools ######################################################################

if ! command -v qemu-system-x86_64 >/dev/null || [[ ! -x /usr/sbin/sfdisk ]] || ! command -v mkfs.btrfs >/dev/null || ! command -v mkfs.vfat >/dev/null || ! command -v pnmtojpeg >/dev/null || ! ls /usr/share/OVMF/OVMF_CODE*.fd >/dev/null 2>&1; then
    echo "::group::Install QEMU, the UEFI firmware and the picture tools"
    sudo apt-get update -qq
    sudo apt-get install -y -qq --no-install-recommends qemu-system-x86 ovmf netpbm fdisk btrfs-progs dosfstools >/dev/null
    echo "::endgroup::"
fi
# The first of the given files that exists
first_file() {
    local file
    for file in "$@"; do
        if [[ -f "${file}" ]]; then
            echo "${file}"
            return 0
        fi
    done
    echo "None of these files exist: $*" >&2
    ls -la /usr/share/OVMF /usr/share/ovmf 2>&1 | head -n 40 >&2 || :
    return 1
}
# The virtual PC's UEFI firmware (no Secure Boot) and its empty settings
OVMF_CODE="$(first_file /usr/share/OVMF/OVMF_CODE_4M.fd /usr/share/OVMF/OVMF_CODE.fd /usr/share/edk2/ovmf/OVMF_CODE.fd)"
OVMF_VARS="$(first_file /usr/share/OVMF/OVMF_VARS_4M.fd /usr/share/OVMF/OVMF_VARS.fd /usr/share/edk2/ovmf/OVMF_VARS.fd)"
echo "Firmware: ${OVMF_CODE}"
# What the PC runs on; the Secure Boot part below changes both
FIRMWARE="${OVMF_CODE}" MACHINE=(-machine q35)
test -e /dev/kvm || { echo "This machine has no KVM; the image test cannot run here." >&2; exit 1; }

[[ -f "${WORK}/key" ]] || ssh-keygen -q -t ed25519 -N '' -C reimei-image-test -f "${WORK}/key"

### The virtual PC #############################################################

# Runs a command in the virtual PC as root
vm() {
    ssh -q -i "${WORK}/key" -p "${SSH_PORT}" \
        -o StrictHostKeyChecking=no -o UserKnownHostsFile=/dev/null -o LogLevel=ERROR \
        -o ConnectTimeout=8 -o ServerAliveInterval=15 -o ServerAliveCountMax=8 \
        root@127.0.0.1 "$@"
}

# Sends one command to QEMU itself (not to the system inside it)
qemu_command() {
    sudo python3 - "${WORK}/monitor.sock" "$1" <<'PY'
import socket, sys, time
s = socket.socket(socket.AF_UNIX)
s.connect(sys.argv[1])
s.settimeout(3)
def drain():
    try:
        while s.recv(65536):
            pass
    except OSError:
        pass
drain()
s.sendall((sys.argv[2] + "\n").encode())
time.sleep(2)
drain()
s.close()
PY
}

# Presses keys on the virtual PC's keyboard, one after the other
press() {
    local key
    for key in "$@"; do
        qemu_command "sendkey ${key}" || :
    done
}

# Whether the installer's first screen is up: its blue "Begin" button is in the
# middle of the picture, where no boot menu or start-up text has anything blue
begin_button_is_up() {
    local ppm="${WORK}/screens/look.ppm"
    sudo rm -f "${ppm}"
    qemu_command "screendump ${ppm}" || return 1
    sudo python3 - "${ppm}" <<'PY'
import sys
data = open(sys.argv[1], "rb").read()
magic, width, height, _, pixels = data.split(maxsplit=4) if data[:2] == b"P6" else sys.exit(1)
width, height = int(width), int(height)
pixels = data[-width * height * 3:]
blue = total = 0
for y in range(int(height * .71), int(height * .76)):
    for x in range(int(width * .455), int(width * .545)):
        r, g, b = pixels[(y * width + x) * 3:(y * width + x) * 3 + 3]
        total += 1
        blue += b > 120 and b > r + 60
sys.exit(0 if blue > total * .6 else 1)
PY
}

# How much has been written to the virtual drive, in MB
written_to_drive() {
    sudo du --block-size=1M "${DISK}" | cut -f1
}

# Takes a picture of the virtual PC's screen
screenshot() {
    local name="$1" ppm="${WORK}/screens/$1.ppm" jpg="${WORK}/screens/$1.jpg"
    sudo rm -f "${ppm}"
    qemu_command "screendump ${ppm}" || { echo "  note  no picture of the screen (${name})"; return 0; }
    sudo chmod a+r "${ppm}" 2>/dev/null || { echo "  note  no picture of the screen (${name})"; return 0; }
    pnmtojpeg -quality 80 "${ppm}" > "${jpg}" 2>/dev/null || return 0
    # A smaller copy as text in the log
    echo "::group::Screen: ${name}"
    echo "-----BEGIN SCREEN ${name}-----"
    pamscale -xsize 800 "${ppm}" 2>/dev/null | pnmtojpeg -quality 55 2>/dev/null | base64 -w 120
    echo "-----END SCREEN ${name}-----"
    echo "::endgroup::"
    rm -f "${ppm}"
}

# The image has to be in the administrator's store for the installation
fetch_image() {
    local image="$1"
    sudo podman image exists "${image}" && return 0
    echo "::group::Fetch ${image}"
    if podman image exists "${image}" 2>/dev/null; then
        podman save "${image}" | sudo podman load
    else
        sudo podman pull "${image}"
    fi
    echo "::endgroup::"
}

install_to_drive() {
    local image="$1"
    shift
    fetch_image "${image}"
    echo "::group::Install ${image} onto the virtual drive"
    sudo rm -f "${DISK}"
    truncate -s 64G "${DISK}"
    cp -f "${WORK}/key.pub" "${WORK}/authorized_keys"
    # The boot options only make the PC usable by the test: text on the serial
    # port, remote access for the checks, and no download of the default apps
    # (several gigabytes that the checks do not need).
    sudo podman run --rm --privileged --pid=host \
        --security-opt label=type:unconfined_t \
        -v /dev:/dev \
        -v /var/lib/containers:/var/lib/containers \
        -v "${WORK}:/output" \
        "${image}" \
        bootc install to-disk --generic-image --via-loopback --wipe \
        --filesystem btrfs \
        --root-ssh-authorized-keys /output/authorized_keys \
        --karg console=ttyS0,115200 \
        --karg systemd.show_status=true \
        --karg systemd.wants=sshd.service \
        --karg systemd.mask=reimei-first-boot-apps.service \
        "$@" \
        /output/disk.raw
    echo "::endgroup::"
}

# A PC that is already in use: the drive is laid out the way the installer does it,
# with /boot as a partition of its own and the home folders in their own subvolume.
# (install_to_drive keeps /boot on the system partition. No installed PC looks like
# that, and there ostree can lose /boot while the PC shuts down, before it has put a
# downloaded update in place.)
install_like_the_installer() {
    local image="$1" loop target="${WORK}/target" root boot efi fstab status=0
    shift
    fetch_image "${image}"
    echo "::group::Install ${image} onto the virtual drive, laid out as the installer does it"
    sudo rm -f "${DISK}"
    truncate -s 64G "${DISK}"
    cp -f "${WORK}/key.pub" "${WORK}/authorized_keys"
    /usr/sbin/sfdisk --quiet "${DISK}" <<'LAYOUT'
label: gpt
size=1MiB, type=21686148-6449-6E6F-744E-656564454649
size=600MiB, type=C12A7328-F81F-11D2-BA4B-00A0C93EC93B
size=2GiB, type=BC13C2FF-59E6-4262-A352-B275FD6F7172
type=4F68BCE3-E8CD-4DB1-96E7-FBCAF984B709
LAYOUT
    loop="$(sudo losetup --find --show --partscan "${DISK}")"
    sudo udevadm settle || :
    sudo mkfs.vfat -F 32 "${loop}p2" >/dev/null
    sudo mkfs.ext4 -q "${loop}p3"
    sudo mkfs.btrfs -q "${loop}p4"
    sudo mkdir -p "${target}"
    sudo mount "${loop}p4" "${target}"
    sudo btrfs -q subvolume create "${target}/root"
    sudo btrfs -q subvolume create "${target}/home"
    sudo python3 -c 'import os, sys; os.setxattr(sys.argv[1], "security.selinux", b"system_u:object_r:home_root_t:s0\0")' "${target}/home"
    sudo umount "${target}"
    sudo mount -o subvol=root,compress=zstd:1 "${loop}p4" "${target}"
    sudo mkdir "${target}/boot"
    sudo mount "${loop}p3" "${target}/boot"
    sudo mkdir "${target}/boot/efi"
    sudo mount "${loop}p2" "${target}/boot/efi"
    sudo podman run --rm --privileged --pid=host \
        --security-opt label=type:unconfined_t \
        -v /dev:/dev \
        -v /var/lib/containers:/var/lib/containers \
        -v "${WORK}:/output" \
        -v "${target}:/target" \
        "${image}" \
        bootc install to-filesystem --generic-image --skip-finalize \
        --root-ssh-authorized-keys /output/authorized_keys \
        --karg console=ttyS0,115200 \
        --karg systemd.show_status=true \
        --karg systemd.wants=sshd.service \
        --karg systemd.mask=reimei-first-boot-apps.service \
        "$@" \
        /target || status=$?
    if ((status == 0)); then
        # The list of partitions as the installer writes it
        root="UUID=$(sudo blkid -s UUID -o value "${loop}p4")"
        boot="UUID=$(sudo blkid -s UUID -o value "${loop}p3")"
        efi="UUID=$(sudo blkid -s UUID -o value "${loop}p2")"
        fstab="$(sudo find "${target}/ostree/deploy" -path '*/deploy/*.0/etc/fstab' -print -quit)"
        sudo tee "${fstab:?no list of partitions in the installed system}" <<FSTAB
${root} / btrfs subvol=root,compress=zstd:1 0 0
${boot} /boot ext4 defaults 1 2
${efi} /boot/efi vfat umask=0077,shortname=winnt 0 2
${root} /var/home btrfs subvol=home,compress=zstd:1 0 0
FSTAB
    fi
    sudo umount --recursive "${target}"
    sudo losetup --detach "${loop}"
    echo "::endgroup::"
    return "${status}"
}

# Extra arguments are passed on to QEMU (an installer disc, for example)
start_vm() {
    # The PC's firmware settings start empty, unless this is the same PC starting again
    [[ -n "${SAME_PC:-}" && -f "${WORK}/vars.fd" ]] || cp -f "${OVMF_VARS}" "${WORK}/vars.fd"
    sudo rm -f "${SERIAL}" "${WORK}/monitor.sock" "${WORK}/qemu.pid"
    sudo qemu-system-x86_64 \
        -enable-kvm -cpu host -smp 4 -m 6144 "${MACHINE[@]}" \
        -drive if=pflash,format=raw,readonly=on,file="${FIRMWARE}" \
        -drive if=pflash,format=raw,file="${WORK}/vars.fd" \
        -drive if=virtio,format=raw,cache=unsafe,file="${DISK}" \
        -netdev "user,id=net0,hostfwd=tcp:127.0.0.1:${SSH_PORT}-:22" -device virtio-net-pci,netdev=net0 \
        -device virtio-vga -display none \
        -smbios "type=11,value=io.systemd.credential.binary:ssh.authorized_keys.root=$(base64 -w 0 "${WORK}/key.pub")" \
        -monitor "unix:${WORK}/monitor.sock,server,nowait" \
        -serial "file:${SERIAL}" \
        -daemonize -pidfile "${WORK}/qemu.pid" \
        "$@"
}

vm_is_running() {
    [[ -f "${WORK}/qemu.pid" ]] && sudo kill -0 "$(sudo cat "${WORK}/qemu.pid")" 2>/dev/null
}

stop_vm() {
    if [[ -f "${WORK}/qemu.pid" ]]; then
        sudo kill "$(sudo cat "${WORK}/qemu.pid")" 2>/dev/null || :
        sudo rm -f "${WORK}/qemu.pid"
    fi
}

show_serial() {
    sudo chmod a+r "${SERIAL}" 2>/dev/null || :
    echo "::group::Last lines the PC printed while starting"
    tail -n "${1:-120}" "${SERIAL}" 2>/dev/null | cut -c1-220 || :
    echo "::endgroup::"
}

wait_for_vm() {
    local limit="${1:-600}" waited=0
    until vm true 2>/dev/null; do
        sleep 5
        waited=$((waited + 5))
        if ((waited >= limit)); then
            echo "The virtual PC did not answer within ${limit} s"
            show_serial 200
            screenshot "no-answer"
            return 1
        fi
    done
    echo "The virtual PC answers after about ${waited} s"
}

restart_vm() {
    vm systemctl reboot || :
    # first gone, then back
    local waited=0
    while vm true 2>/dev/null && ((waited < 180)); do
        sleep 3
        waited=$((waited + 3))
    done
    sleep 5
    wait_for_vm 900
}

# Runs one part of tests/image-checks.sh inside the virtual PC
checks() {
    vm 'cat > /var/tmp/image-checks.sh' < "${HERE}/image-checks.sh"
    if ! vm bash /var/tmp/image-checks.sh "$@"; then
        failed=1
    fi
}

# What the first start does, without the screens: create the account, then
# let the sign-in screen start and sign that account in. The sign-in screen
# waits for the first start to end and then comes up by itself. It must not be
# restarted after that: the second sign-in would meet the first one's desktop
# still closing down, and the picture freezes.
create_account_and_sign_in() {
    vm bash -s <<VM
set -u
# When Reimei's first-start screens did not appear in time, KDE's own take over
# and sign in to an account of their own. That must not win over the test's.
no_setup_sign_in() {
    grep -rlE '^User=plasma-setup' /etc/plasmalogin.conf /etc/plasmalogin.conf.d /etc/sddm.conf /etc/sddm.conf.d /run/plasmalogin.conf.d /run/sddm.conf.d 2>/dev/null |
        while read -r file; do echo "KDE's first-start setup had taken over (\${file})"; rm -f "\${file}"; done
}
id ${TEST_USER} >/dev/null 2>&1 || useradd --create-home --groups wheel --comment "Test Person" --shell /bin/bash ${TEST_USER}
echo '${TEST_USER}:reimei-test' | chpasswd
mkdir -p /etc/plasmalogin.conf.d /etc/sddm.conf.d
printf '[Autologin]\nUser=${TEST_USER}\nSession=plasma.desktop\nRelogin=false\n' > /etc/plasmalogin.conf.d/90-image-test.conf
cp /etc/plasmalogin.conf.d/90-image-test.conf /etc/sddm.conf.d/90-image-test.conf
touch /etc/reimei-first-start-done /etc/plasma-setup-done
if ! systemctl is-active --quiet display-manager.service; then
    systemctl kill reimei-first-start.service plasma-setup.service 2>/dev/null
    for _ in \$(seq 1 15); do
        sleep 2
        systemctl is-active --quiet display-manager.service && break
    done
    taken="\$(no_setup_sign_in)"
    if [[ -z "\${taken}" ]]; then
        systemctl --no-block start display-manager.service
        exit 0
    fi
    echo "\${taken}"
fi
no_setup_sign_in
systemctl --no-block restart display-manager.service
VM
}

wait_for_desktop() {
    local waited=0
    until vm pgrep -u "${TEST_USER}" -x plasmashell >/dev/null 2>&1; do
        sleep 5
        waited=$((waited + 5))
        if ((waited >= 420)); then
            echo "  FAIL  the desktop did not start within 7 minutes"
            failed=1
            vm 'systemctl status --no-pager --lines=25 display-manager.service; journalctl -b --no-pager -p warning | tail -n 80' 2>&1 | cut -c1-220 || :
            return 0
        fi
    done
    echo "  ok    signed in; the desktop started after about ${waited} s"
    # time for the taskbar, the wallpaper and the first-sign-in window to appear
    sleep 45
    # KDE shows a loading picture until the desktop has drawn itself. If it is
    # still there now, a person would be looking at it instead of the desktop.
    if vm pgrep -u "${TEST_USER}" -f ksplashqml >/dev/null 2>&1; then
        echo "  FAIL  the loading screen is still up 45 s after the desktop started"
        failed=1
    fi
}

# What the signed-in session is doing, for finding out why a screen looks wrong
session_details() {
    echo "::group::Inside the signed-in session"
    vm bash -s <<VM 2>&1 | cut -c1-240 || :
echo "--- crashed programs"
coredumpctl list --no-pager 2>&1 | tail -n 20
coredumpctl info --no-pager 2>/dev/null | grep -E 'PID:|Signal:|Command Line:|Unit:|#[0-9]+ ' | head -n 60
echo "--- sessions; screen in front: \$(cat /sys/class/tty/tty0/active)"
loginctl list-sessions --no-pager
echo "--- programs"
ps -eo user:12,pid,ppid,stat,etimes,pcpu,args --sort=pid | grep -E '^(${TEST_USER}|plasmalogin|sddm) |cage|plasmalogin|sddm' | grep -v ' grep ' | cut -c1-200 | head -n 90
echo "--- sign-in screen's log"
journalctl -b --no-pager -u plasmalogin.service -u sddm.service | tail -n 40
echo "--- the user's log"
journalctl -b --no-pager _UID=\$(id -u ${TEST_USER}) -p notice | tail -n 120
echo "--- the display"
ls -l /dev/dri
journalctl -b -k --no-pager | grep -i -E 'drm|virtio_gpu|fbcon' | tail -n 20
VM
    echo "::endgroup::"
}

# A picture taken by the desktop itself, next to the one from the PC's screen output
desktop_picture() {
    local name="$1" uid
    uid="$(vm id -u "${TEST_USER}")"
    vm "rm -f /tmp/desktop-picture.png; timeout 60 runuser -u ${TEST_USER} -- env XDG_RUNTIME_DIR=/run/user/${uid} DBUS_SESSION_BUS_ADDRESS=unix:path=/run/user/${uid}/bus WAYLAND_DISPLAY=\$(tr '\\0' '\\n' < /proc/\$(pgrep -u ${TEST_USER} -x plasmashell | head -n 1)/environ | sed -n 's/^WAYLAND_DISPLAY=//p') QT_QPA_PLATFORM=wayland spectacle --background --nonotify --fullscreen --output /tmp/desktop-picture.png >/dev/null 2>&1; sleep 2; cat /tmp/desktop-picture.png" > "${WORK}/screens/${name}.png" 2>/dev/null || :
    [[ -s "${WORK}/screens/${name}.png" ]] || { echo "  note  the desktop took no picture of itself (${name})"; return 0; }
    echo "::group::Screen: ${name}"
    echo "-----BEGIN SCREEN ${name}-----"
    pngtopnm "${WORK}/screens/${name}.png" 2>/dev/null | pamscale -xsize 800 2>/dev/null | pnmtojpeg -quality 55 2>/dev/null | base64 -w 120 || :
    echo "-----END SCREEN ${name}-----"
    echo "::endgroup::"
}

# The desktop in use: two windows, then the Start menu, opened with the Windows key
desktop_in_use() {
    local name="$1" uid
    uid="$(vm id -u "${TEST_USER}")"
    vm "for program in 'reimei-files /home/${TEST_USER}' 'kwrite /etc/os-release'; do runuser -u ${TEST_USER} -- env XDG_RUNTIME_DIR=/run/user/${uid} DBUS_SESSION_BUS_ADDRESS=unix:path=/run/user/${uid}/bus systemd-run --user --quiet --collect \${program} || :; sleep 6; done" || :
    sleep 6
    screenshot "${name}-windows"
    qemu_command "sendkey meta_l"
    sleep 6
    screenshot "${name}-start-menu"
    qemu_command "sendkey esc"
    sleep 1
    vm "pkill -u ${TEST_USER} -f 'reimei-files|kwrite'" || :
}

trap 'stop_vm; sudo podman rm -f reimei-test-registry >/dev/null 2>&1 || :' EXIT

### A new PC ###################################################################

# From the first start of a freshly installed PC to the checks
first_start_to_desktop() {
    # Before any account exists, Reimei's own first-start screens are up. The
    # page leaves a "ready" file once it has drawn itself.
    local state waited=0 ready=0
    while ((waited < 120)); do
        if vm test -e /run/reimei-first-start/ready 2>/dev/null; then
            ready=1
            break
        fi
        sleep 5
        waited=$((waited + 5))
    done
    sleep 5
    screenshot "1-first-start"
    echo "First start (no account yet):"
    state="$(vm systemctl is-active reimei-first-start.service 2>/dev/null || :)"
    if ((ready)) && [[ "${state}" == activating ]]; then
        echo "  ok    Reimei's first-start screens are up"
    else
        echo "  FAIL  Reimei's first-start screens did not come up (page ready: ${ready}, service: ${state})"
        failed=1
        vm 'journalctl -b --no-pager -u reimei-first-start.service | tail -n 40' 2>&1 | cut -c1-220 || :
    fi

    create_account_and_sign_in
    wait_for_desktop
    screenshot "2-first-sign-in"
    if vm pgrep -u "${TEST_USER}" -f reimei-setup >/dev/null 2>&1; then
        echo "  ok    Reimei Setup opened at the first sign-in"
    else
        echo "  FAIL  Reimei Setup did not open at the first sign-in"
        failed=1
    fi
    vm pkill -u "${TEST_USER}" -f reimei-setup || :
    sleep 8
    screenshot "3-desktop"
    desktop_picture "3-desktop-from-inside"
    desktop_in_use "4-in-use"

    checks system "${GRAPHICS}"
    checks desktop "${TEST_USER}"
}

# A Windows program has to start and do its work. That needs a download from
# Steam's servers: with WINDOWS_CHECK=report a download that failed is only a
# warning. Anything else that goes wrong fails the test. off skips it.
windows_program() {
    local wanted="${WINDOWS_CHECK:-required}"
    [[ "${wanted}" == off ]] && return 0
    echo "::group::Make a small Windows program"
    cat > "${WORK}/hello.c" <<'C'
#include <windows.h>
#include <stdio.h>
#include <string.h>

/* Asks Windows which version it is and writes that into a file beside itself. */
int main(void)
{
    char text[200];
    DWORD written = 0;
    OSVERSIONINFOA version;
    HANDLE file;

    ZeroMemory(&version, sizeof version);
    version.dwOSVersionInfoSize = sizeof version;
    GetVersionExA(&version);
    snprintf(text, sizeof text, "written by a Windows program, which was told it runs on Windows %lu.%lu\r\n",
             (unsigned long)version.dwMajorVersion, (unsigned long)version.dwMinorVersion);
    file = CreateFileA("reimei-windows-test.txt", GENERIC_WRITE, 0, NULL, CREATE_ALWAYS, FILE_ATTRIBUTE_NORMAL, NULL);
    if (file == INVALID_HANDLE_VALUE)
        return 3;
    if (!WriteFile(file, text, (DWORD)strlen(text), &written, NULL))
        return 4;
    CloseHandle(file);
    return 0;
}
C
    local made=0
    if command -v x86_64-w64-mingw32-gcc >/dev/null || sudo apt-get install -y -qq --no-install-recommends gcc-mingw-w64-x86-64 >/dev/null; then
        if x86_64-w64-mingw32-gcc -O1 -w -o "${WORK}/hello.exe" "${WORK}/hello.c"; then
            made=1
            ls -l "${WORK}/hello.exe"
        fi
    fi
    echo "::endgroup::"
    # 0 it worked, 3 the download from Steam's servers failed, anything else: broken
    local result=1
    if ((made)); then
        vm 'cat > /var/tmp/hello.exe' < "${WORK}/hello.exe"
        vm 'cat > /var/tmp/image-checks.sh' < "${HERE}/image-checks.sh"
        result=0
        vm bash /var/tmp/image-checks.sh windows "${TEST_USER}" /var/tmp/hello.exe || result=$?
        if ((result == 3)); then
            echo "  note  trying once more in two minutes"
            sleep 120
            result=0
            vm bash /var/tmp/image-checks.sh windows "${TEST_USER}" /var/tmp/hello.exe || result=$?
        fi
    else
        echo "  FAIL  the Windows test program could not be made on this machine"
    fi
    if ((result == 3)) && [[ "${wanted}" == report ]]; then
        echo "::warning title=Windows programs::Steam's servers could not be reached, so this build's Windows program check did not run."
    elif ((result)); then
        failed=1
    fi
}

# One file of every kind a person brings from a Windows PC, opened the way a
# double-click opens it. Runs after windows_program, which makes hello.exe and
# shows that Windows programs run at all.
windows_files() {
    local files="${WORK}/from-windows" tool missing=()
    [[ "${WINDOWS_CHECK:-required}" == off ]] && return 0
    if [[ ! -s "${WORK}/hello.exe" ]]; then
        echo "  FAIL  no Windows test program, so the other Windows files were not tried"
        failed=1
        return 0
    fi
    echo "::group::Make files as they come from a Windows PC"
    sudo apt-get install -y -qq --no-install-recommends wixl genisoimage gcc-mingw-w64-i686 >/dev/null || :
    for tool in wixl genisoimage i686-w64-mingw32-gcc; do
        command -v "${tool}" >/dev/null || missing+=("${tool}")
    done
    if ((${#missing[@]})); then
        echo "::endgroup::"
        echo "  FAIL  the Windows files could not be made on this machine (missing: ${missing[*]})"
        failed=1
        return 0
    fi
    rm -rf "${files}"
    python3 "${HERE}/windows-files.py" "${files}"
    cp "${WORK}/hello.exe" "${WORK}/tested.exe"
    # Older programs and most installers are 32-bit
    mkdir -p "${files}/32-bit"
    i686-w64-mingw32-gcc -O1 -w -o "${files}/32-bit/old program.exe" "${WORK}/hello.c"
    # An installer that puts one program in Program Files and in the Start Menu
    cat > "${WORK}/installer.wxs" <<'WXS'
<?xml version="1.0"?>
<Wix xmlns="http://schemas.microsoft.com/wix/2006/wi">
  <Product Id="*" Name="Reimei Test" Language="1033" Version="1.0.0" Manufacturer="Kuraboshi" UpgradeCode="7d1c6a0e-5b0a-4f63-9f0e-2a4a5f0d6c11">
    <Package InstallerVersion="200" Compressed="yes"/>
    <Media Id="1" Cabinet="files.cab" EmbedCab="yes"/>
    <Directory Id="TARGETDIR" Name="SourceDir">
      <Directory Id="ProgramFiles64Folder">
        <Directory Id="INSTALLDIR" Name="Reimei Test">
          <Component Id="Program" Guid="c1b0a3b2-94c5-4f0a-8a55-3f0d1f0e7a21" Win64="yes">
            <File Id="Exe" Name="tested.exe" Source="tested.exe" KeyPath="yes">
              <Shortcut Id="Menu" Directory="ProgramMenuFolder" Name="Reimei Test Program" WorkingDirectory="INSTALLDIR" Advertise="no"/>
            </File>
          </Component>
        </Directory>
      </Directory>
      <Directory Id="ProgramMenuFolder" Name="Programs"/>
    </Directory>
    <Feature Id="Everything" Level="1"><ComponentRef Id="Program"/></Feature>
  </Product>
</Wix>
WXS
    (cd "${WORK}" && wixl -a x64 -o "${files}/program.msi" installer.wxs)
    mkdir -p "${WORK}/disc"
    cp "${WORK}/hello.exe" "${WORK}/disc/setup.exe"
    genisoimage -quiet -J -r -V GAME_DISC -o "${files}/game.iso" "${WORK}/disc"
    ls -l "${files}"
    echo "::endgroup::"
    tar -C "${WORK}" -c from-windows | vm 'rm -rf /var/tmp/from-windows; tar -C /var/tmp -x'
    checks windows-files "${TEST_USER}" /var/tmp/from-windows
    screenshot "4-word-document"
    desktop_picture "4-word-document-from-inside"
}

new_pc() {
    install_to_drive "${IMAGE}" "${NO_CARD[@]}"
    start_vm
    wait_for_vm 600 || { failed=1; return 0; }
    first_start_to_desktop
    windows_program
    windows_files
    checks updater
}

### A PC that is already in use ################################################

# The virtual PC has no NVIDIA card, so on the NVIDIA images the card check would
# rightly move it to the AMD/Intel one in the middle of the test
NO_CARD=()
if [[ "${GRAPHICS}" != amd-intel ]]; then
    NO_CARD=(--karg systemd.mask=reimei-graphics-match.timer)
fi

# A second internal drive, as many gaming PCs have: one ext4 partition named Games
games_drive() {
    local file="${WORK}/games.raw"
    sudo rm -f "${file}"
    truncate -s 2G "${file}"
    echo 'label: gpt
start=2048, type=linux, name=Games' | /usr/sbin/sfdisk --quiet "${file}"
    mkdir -p "${WORK}/games"
    echo "a game library" > "${WORK}/games/library.txt"
    /usr/sbin/mkfs.ext4 -q -L Games -d "${WORK}/games" -E offset=1048576 "${file}" 2000000
}

moved_pc() {
    # As the Reimei installer leaves it: following the public update address
    local had_it=0 own_base=0 no_apps=nokaze-first-boot-apps.service
    sudo podman image exists "${FROM}" && had_it=1
    fetch_image "${FROM}"
    # A PC that already has a Reimei on its own base, or one from before that
    if sudo podman run --rm --network none --entrypoint test "${FROM}" -e /usr/libexec/reimei-migrate; then
        own_base=1 no_apps=reimei-first-boot-apps.service
        echo "The PC starts from a Reimei on its own base"
    else
        echo "The PC starts from an earlier Reimei, built on Bazzite"
    fi
    install_like_the_installer "${FROM}" --target-imgref "${UPDATE_ADDRESS}" \
        --karg systemd.mask=bazzite-flatpak-manager.service \
        --karg "systemd.mask=${no_apps}" \
        "${NO_CARD[@]}"
    # It is on the virtual drive now; the copy on this machine only takes room
    ((had_it)) || sudo podman rmi "${FROM}" >/dev/null 2>&1 || :
    games_drive
    local drive=(-drive "if=none,id=games,format=raw,file=${WORK}/games.raw" -device "nvme,serial=games,drive=games")
    start_vm "${drive[@]}"
    wait_for_vm 900 || { failed=1; return 0; }
    sleep 40
    screenshot "1-before-first-start"

    echo "::group::The PC before the update"
    vm 'cat /usr/lib/os-release; echo; bootc status; echo; uname -r; echo; ls /etc/bazzite 2>/dev/null; cat /proc/cmdline; lsblk -o NAME,SIZE,FSTYPE,MOUNTPOINTS' 2>&1 | cut -c1-220 || :
    echo "::endgroup::"

    create_account_and_sign_in
    wait_for_desktop
    vm "pkill -u ${TEST_USER} -f '(nokaze|reimei)-setup'" || :
    sleep 5
    screenshot "2-before-desktop"

    echo "::group::Use the PC a little: a document, a PC name, an app"
    vm bash -s <<VM || failed=1
set -u
home="\$(getent passwd ${TEST_USER} | cut -d: -f6)"
install -d -o ${TEST_USER} -g ${TEST_USER} "\${home}/Documents"
printf 'written before the update' > "\${home}/Documents/kept.txt"
chown ${TEST_USER}: "\${home}/Documents/kept.txt"
((${own_base})) && touch /var/lib/reimei-test-own-base
# a Windows program from when Reimei's own files still began with "nokaze"
install -d -o ${TEST_USER} -g ${TEST_USER} "\${home}/Games" "\${home}/Games/nokaze-windows" "\${home}/Games/nokaze-windows/drive_c"
printf 'a Windows program' > "\${home}/Games/nokaze-windows/drive_c/kept.txt"
chown ${TEST_USER}: "\${home}/Games/nokaze-windows/drive_c/kept.txt"
# its Lutris games, and the marker of a PC that is past its first start
install -d -o ${TEST_USER} -g ${TEST_USER} "\${home}/.local/share/lutris"
printf 'the list of games' > "\${home}/.local/share/lutris/kept.txt"
chown ${TEST_USER}: "\${home}/.local/share/lutris/kept.txt"
past=/var/lib/nokaze
((${own_base})) && past=/var/lib/reimei
mkdir -p "\${past}"
echo "finished: before the update" > "\${past}/first-boot-apps.done"
echo "Steam at sign-in: \$(grep -m 1 '^Exec=' "\${home}/.config/autostart/steam.desktop" 2>/dev/null || echo not set)"
echo "Wallpaper: \$(grep -hE '^(wallpaperplugin|Image)=' "\${home}/.config/plasma-org.kde.plasma.desktop-appletsrc" | sort -u | paste -sd ' ')"
# where the second drive with games on it is
findmnt --noheadings --output TARGET /dev/nvme0n1p1 | head -n 1 | tee /var/lib/reimei-test-drive
# an own picture on the lock screen and on the sign-in screen, as System Settings
# writes them, and one more app on the taskbar
cp "\$(find /usr/share/wallpapers -name '*.jpg' -o -name '*.png' | head -n 1)" /var/lib/reimei-test-picture
chmod 0644 /var/lib/reimei-test-picture
for file in "\${home}/.config/kscreenlockerrc" /etc/plasmalogin.conf; do
    printf '[Greeter][Wallpaper][org.kde.image][General]\nImage=file:///var/lib/reimei-test-picture\n' >> "\${file}"
    chmod 0644 "\${file}"
done
chown ${TEST_USER}: "\${home}/.config/kscreenlockerrc"
runuser -u ${TEST_USER} -- env XDG_RUNTIME_DIR="/run/user/\$(id -u ${TEST_USER})" DBUS_SESSION_BUS_ADDRESS="unix:path=/run/user/\$(id -u ${TEST_USER})/bus" \
    busctl --user call org.kde.plasmashell /PlasmaShell org.kde.PlasmaShell evaluateScript s '
        panels().forEach(function (panel) { panel.widgets("org.kde.plasma.icontasks").forEach(function (tasks) {
            tasks.currentConfigGroup = ["General"];
            tasks.writeConfig("launchers", String(tasks.readConfig("launchers", "")).split(",").filter(Boolean).concat("applications:org.kde.kwrite.desktop"));
            tasks.reloadConfig();
        }); });'
hostnamectl set-hostname reimei-test-pc
hostname > /var/lib/reimei-test-hostname
# one small app from Flathub, installed the way the app store does
flatpak remote-add --if-not-exists --system flathub https://dl.flathub.org/repo/flathub.flatpakrepo
if timeout 900 flatpak install --system --noninteractive --assumeyes flathub org.kde.kcalc; then
    echo org.kde.kcalc > /var/lib/reimei-test-app
else
    echo "could not install an app (Flathub not reachable?); that part is skipped"
fi
flatpak list --system --app --columns=application
VM
    echo "::endgroup::"

    echo "::group::Offer the new image at the PC's update address"
    # A registry on this machine holds the new image. The PC is told that its
    # usual address is answered from there, so it updates exactly as it will
    # once the new image is published: same address, new content.
    sudo podman rm -f reimei-test-registry >/dev/null 2>&1 || :
    sudo podman run -d --name reimei-test-registry -p "${REGISTRY_PORT}:5000" docker.io/library/registry:2
    sleep 3
    local repository="${UPDATE_ADDRESS%:*}" tag="${UPDATE_ADDRESS##*:}"
    sudo podman push --tls-verify=false "${IMAGE}" "localhost:${REGISTRY_PORT}/reimei-test:${tag}"
    vm bash -s <<VM
set -eu
mkdir -p /etc/containers/registries.conf.d
cat > /etc/containers/registries.conf.d/90-image-test.conf <<CONF
[[registry]]
prefix = "${repository}"
location = "10.0.2.2:${REGISTRY_PORT}/reimei-test"
insecure = true
CONF
VM
    echo "::endgroup::"

    echo "::group::The PC updates itself"
    if ! vm 'bootc upgrade && echo && bootc status' 2>&1 | cut -c1-220; then
        echo "  FAIL  the update did not download"
        failed=1
    fi
    echo "::endgroup::"

    local digest
    digest="$(vm bootc status --format=json 2>/dev/null | jq -r '.status.staged.image.imageDigest // empty' 2>/dev/null || :)"
    echo "::group::Before the restart"
    vm 'ostree admin status; systemctl status --no-pager --lines=5 ostree-finalize-staged.service ostree-finalize-staged-hold.service; df -h /boot /sysroot; grub2-editenv /boot/grub2/grubenv list; cat /boot/loader/entries/*.conf' 2>&1 | cut -c1-220 || :
    echo "::endgroup::"

    echo "Restart into the new system:"
    if ! restart_vm; then
        echo "  FAIL  the PC did not come back after the update"
        failed=1
        return 0
    fi
    echo "  ok    the PC restarted"
    local now
    now="$(vm bootc status --format=json 2>/dev/null | jq -r '.status.booted.image.imageDigest // empty' 2>/dev/null || :)"
    if [[ -n "${digest}" && "${now}" == "${digest}" ]]; then
        echo "  ok    it runs the new system"
    else
        echo "  FAIL  it did not start the new system (runs ${now:-?}, the update is ${digest:-?})"
        failed=1
        echo "::group::Why the new system did not start"
        vm 'ostree admin status; grub2-editenv /boot/grub2/grubenv list; cat /boot/loader/entries/*.conf; journalctl --list-boots --no-pager; for n in -1 0; do echo "--- start ${n}"; journalctl -b "${n}" --no-pager -u "ostree-finalize-staged*" -u "greenboot*" -u "bootc*" -u "rpm-ostree*" | tail -n 120; done; echo "--- last lines before the restart"; journalctl -b -1 --no-pager | tail -n 150' 2>&1 | cut -c1-260 || :
        echo "::endgroup::"
        return 0
    fi
    wait_for_desktop
    vm pkill -u "${TEST_USER}" -f reimei-setup || :
    sleep 5
    screenshot "3-after-desktop"

    checks system "${GRAPHICS}"
    checks moved "${TEST_USER}"
    checks desktop "${TEST_USER}"

    echo "::group::Reimei's updater on the moved PC"
    # Started the way its timer does: it must find the system up to date and
    # update the apps
    if vm systemctl start reimei-update.service; then
        echo "  ok    the updater ran"
    else
        echo "  FAIL  the updater reported a problem"
        failed=1
    fi
    vm journalctl -b --no-pager -u reimei-update.service 2>&1 | tail -n 40 | cut -c1-220 || :
    echo "::endgroup::"
    checks updater

    echo "::group::The PC after the update"
    vm 'bootc status; echo; cat /proc/cmdline; echo; journalctl -b --no-pager -u reimei-migrate.service | tail -n 20' 2>&1 | cut -c1-220 || :
    echo "::endgroup::"
}

### Secure Boot ################################################################
# The same PC with Secure Boot switched on. Its NVIDIA driver is signed with a key
# the PC does not know at first, so it must be refused. Then the key is added the
# way a user does it, blue screen included, and the driver must be let in. There
# is no NVIDIA card here: a driver that was let in says "No such device".

secure_boot_pc() {
    local certificate=/usr/share/reimei/secure-boot/reimei.der driver kernel_signer answer waited stage
    driver="$(vm 'modinfo -F signer nvidia' 2>/dev/null || :)"
    if [[ -z "${driver}" ]]; then
        if [[ -n "${SECURE_BOOT_KEYS:-}" ]]; then
            echo "  FAIL  the NVIDIA driver is not signed although there is a key"
            failed=1
        else
            echo "  note  the NVIDIA driver is not signed; the Secure Boot part is skipped"
        fi
        return 0
    fi
    echo "  note  the NVIDIA driver is signed by: ${driver}"
    # A pull request's image is signed with a key made for that run
    if vm test -e /usr/share/reimei/secure-boot/throwaway-test.der; then
        certificate=/usr/share/reimei/secure-boot/throwaway-test.der
    fi

    if ! command -v virt-fw-vars >/dev/null; then
        sudo apt-get install -y -qq --no-install-recommends python3-virt-firmware >/dev/null
    fi
    # Firmware that enforces Secure Boot and trusts Microsoft's keys, like a bought PC
    FIRMWARE="$(first_file /usr/share/OVMF/OVMF_CODE_4M.secboot.fd /usr/share/OVMF/OVMF_CODE_4M.ms.fd)"
    MACHINE=(-machine "q35,smm=on" -global "driver=cfi.pflash01,property=secure,value=on")
    cp -f "$(first_file /usr/share/OVMF/OVMF_VARS_4M.ms.fd)" "${WORK}/factory.fd"
    # With Reimei's own kernel the PC needs that kernel's key to start at all
    kernel_signer="$(vm cat /usr/share/reimei/kernel-signer 2>/dev/null || :)"
    if [[ "${kernel_signer}" =~ ^[0-9a-f]{64}$ ]]; then
        vm cat /usr/share/reimei/secure-boot/reimei.der | openssl x509 -inform der -out "${WORK}/kernel.pem"
        virt-fw-vars --inplace "${WORK}/factory.fd" --add-mok 605dab50-e046-4300-abb6-3dd810dd8b23 "${WORK}/kernel.pem"
    elif [[ "${kernel_signer}" != fedora ]]; then
        echo "  note  the kernel has no signature that a PC trusts; the Secure Boot part is skipped"
        return 0
    fi

    vm systemctl poweroff || :
    for waited in $(seq 1 60); do
        vm_is_running || break
        sleep 3
    done
    stop_vm
    sudo cp -f "${WORK}/factory.fd" "${WORK}/vars.fd"
    SAME_PC=1 start_vm "$@"
    if ! wait_for_vm 600; then
        echo "  FAIL  the PC does not start with Secure Boot on"
        failed=1
        return 0
    fi
    expect() {   # what, command, wanted text
        answer="$(vm "$2" 2>&1 || :)"
        if [[ "${answer}" == *"$3"* ]]; then
            echo "  ok    $1"
        else
            echo "  FAIL  $1: $(tail -n 3 <<<"${answer}" | paste -sd ' ')"
            failed=1
        fi
    }
    local key="REIMEI_CERTIFICATE=${certificate} /usr/libexec/reimei-secure-boot-key"
    expect "Secure Boot is on" 'mokutil --sb-state' 'SecureBoot enabled'
    expect "updates are allowed" '/usr/libexec/reimei-secure-boot-check && echo allowed' 'allowed'
    if [[ "${kernel_signer}" == fedora || "${certificate}" == */throwaway-test.der ]]; then
        expect "the driver is refused before its key is known" 'modprobe nvidia' 'Key was rejected'
        expect "the PC knows that the key is missing" "${key} status" 'missing'
        expect "the signed-in user can see that too" "runuser -u ${TEST_USER} -- env ${key} status" 'missing'
        expect "the key is asked for" "${key} enroll && ${key} status" 'waiting'

        echo "Restart, and confirm the key on the blue screen:"
        vm systemctl reboot || :
        waited=0
        while vm true 2>/dev/null && ((waited < 120)); do sleep 2; waited=$((waited + 2)); done
        # "Press any key to perform MOK management": shown for 10 seconds only
        for _ in $(seq 1 15); do press x; done
        screenshot "sb-1-menu"
        for stage in "2-enroll" "3-continue" "4-yes"; do
            press down ret
            screenshot "sb-${stage}"
        done
        press r e i m e i ret
        screenshot "sb-5-done"
        press ret
        if ! wait_for_vm 600; then
            echo "  FAIL  the PC did not start again after the blue screen"
            failed=1
            return 0
        fi
        expect "the key was accepted" "${key} status" 'enrolled'
        expect "the signed-in user can see that too" "runuser -u ${TEST_USER} -- env ${key} status" 'enrolled'
    fi
    expect "the driver is let in" 'modprobe nvidia' 'No such device'
    vm 'dmesg | grep -i -E "secure ?boot|lockdown|NVRM|nvidia" | tail -n 20' 2>&1 | cut -c1-200 | sed 's/^/        /' || :
}

### The installer ISO ##########################################################

iso_pc() {
    local disc=(-drive "if=none,id=disc,media=cdrom,readonly=on,format=raw,file=${ISO}" -device "ide-cd,drive=disc,bootindex=0")
    sudo rm -f "${DISK}"
    truncate -s 64G "${DISK}"

    # 1. Start from the disc, as a person does.
    echo "The installer as a person meets it:"
    start_vm "${disc[@]}" -no-reboot
    sleep 15
    screenshot "iso-1-boot-menu"
    # Enter: take the boot menu's own choice now instead of waiting out its countdown.
    # That choice checks the disc for damage first, then starts the installer.
    press ret
    local waited=0
    until begin_button_is_up; do
        sleep 10
        waited=$((waited + 10))
        if ((waited >= 600)); then
            echo "  FAIL  Reimei's installer screens did not come up"
            failed=1
            screenshot "iso-2-no-screens"
            show_serial 80
            return 0
        fi
    done
    echo "  ok    Reimei's installer screens came up after about ${waited} s"
    sleep 10
    screenshot "iso-2-welcome"

    # 2. Go through the screens with the keyboard: Begin, the one drive there is,
    # Continue, the tick box, Erase drive and install.
    press tab ret
    sleep 3
    press tab ret
    screenshot "iso-3-drive"
    press tab tab ret
    sleep 3
    press tab spc
    screenshot "iso-4-confirm"
    press tab ret
    waited=0
    until (($(written_to_drive) > 300)); do
        sleep 10
        waited=$((waited + 10))
        if ((waited >= 600)); then
            echo "  FAIL  the installer screens did not start the installation"
            failed=1
            screenshot "iso-5-not-started"
            return 0
        fi
    done
    echo "  ok    the screens started the installation"
    # The installer restarts the PC when it is done; with -no-reboot that ends QEMU
    waited=0
    while vm_is_running; do
        sleep 15
        waited=$((waited + 15))
        if ((waited == 120)) || ((waited % 600 == 0)); then
            screenshot "iso-5-installing-after-$((waited / 60))min"
        fi
        if ((waited >= 3600)); then
            echo "  FAIL  the installation was not finished after an hour"
            screenshot "iso-6-not-finished"
            failed=1
            return 0
        fi
    done
    echo "  ok    the installer finished and restarted the PC after about $((waited / 60)) minutes"
    sudo rm -f "${WORK}/qemu.pid"

    # 3. The installed PC, without the disc
    # Nothing was added to it for the test. The virtual PC's firmware hands it two
    # settings instead: remote access for the checks, and no download of the default
    # apps (several gigabytes that the checks do not need).
    SAME_PC=1 start_vm \
        -smbios "type=11,value=io.systemd.credential.binary:systemd.unit-dropin.multi-user.target~image-test=$(printf '[Unit]\nWants=sshd.service\n' | base64 -w 0)" \
        -smbios "type=11,value=io.systemd.credential.binary:systemd.unit-dropin.reimei-first-boot-apps.service~image-test=$(printf '[Unit]\nConditionPathExists=/nowhere\n' | base64 -w 0)"
    wait_for_vm 900 || { failed=1; return 0; }
    # Where it will look for updates: the public address, not the disc it came from
    local follows
    follows="$(vm bootc status --format=json 2>/dev/null | jq -r '.status.booted.image.image | "\(.transport) \(.image)"' 2>/dev/null || :)"
    if [[ "${follows}" == "registry ${UPDATE_ADDRESS}" ]]; then
        echo "  ok    it takes its updates from ${UPDATE_ADDRESS}"
    else
        echo "  FAIL  it would take its updates from '${follows}', not from ${UPDATE_ADDRESS}"
        failed=1
    fi
    echo "::group::The installed PC"
    vm 'bootc status; echo; cat /proc/cmdline; echo; lsblk -o NAME,SIZE,FSTYPE,PARTTYPENAME,MOUNTPOINTS; cat /etc/fstab' 2>&1 | cut -c1-220 || :
    echo "::endgroup::"
    first_start_to_desktop
}

if [[ -n "${ISO}" ]]; then
    iso_pc
elif [[ -n "${FROM}" ]]; then
    moved_pc
    if [[ "${GRAPHICS}" == nvidia* ]] && ((failed == 0)); then
        echo "The same PC with Secure Boot on"
        secure_boot_pc -drive "if=none,id=games,format=raw,file=${WORK}/games.raw" -device "nvme,serial=games,drive=games"
    fi
else
    new_pc
fi

if ((failed)) || [[ -n "${DETAILS:-}" ]]; then session_details; fi
show_serial 60
stop_vm

if ((failed)); then
    echo "::error title=Image test::${FROM:+Update from ${FROM}: }${ISO:+Installer ISO: }the image did not pass. Look for FAIL above."
    exit 1
fi
echo "Image test passed."
