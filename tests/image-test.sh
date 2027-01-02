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
#       the new system runs. This is how a PC installed from the earlier,
#       Bazzite-based Reimei is proven to survive the move to Reimei's own base.
#
# Pictures of the screen are saved in the work folder (screens/) and printed
# into the log as text, so a build log alone shows what the PC showed.
# Needs a Linux machine with KVM, podman and sudo. Used by the build workflow.

set -euo pipefail

HERE="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"

FROM=""
if [[ "${1:-}" == "--from" ]]; then
    FROM="${2:?--from needs the image to start from}"
    shift 2
fi
IMAGE="${1:?Usage: image-test.sh [--from OLD_IMAGE] IMAGE}"

WORK="${IMAGE_TEST_DIR:-$(mktemp -d /var/tmp/reimei-image-test.XXXXXX)}"
# Where installed PCs fetch their updates from
UPDATE_ADDRESS="${UPDATE_ADDRESS:-ghcr.io/pgngamer/reimei:latest}"
GRAPHICS="${GRAPHICS:-amd-intel}"
SSH_PORT="${SSH_PORT:-2222}"
REGISTRY_PORT="${REGISTRY_PORT:-5000}"
DISK="${WORK}/disk.raw"
SERIAL="${WORK}/serial.log"
TEST_USER=tester
failed=0

mkdir -p "${WORK}/screens"
echo "Image test in ${WORK}: ${FROM:+from ${FROM} to }${IMAGE}"

### Tools ######################################################################

if ! command -v qemu-system-x86_64 >/dev/null || ! command -v pnmtojpeg >/dev/null || ! ls /usr/share/OVMF/OVMF_CODE*.fd >/dev/null 2>&1; then
    sudo apt-get update -qq
    sudo apt-get install -y -qq --no-install-recommends qemu-system-x86 ovmf netpbm
fi
OVMF_CODE="$(ls /usr/share/OVMF/OVMF_CODE_4M.fd /usr/share/OVMF/OVMF_CODE.fd 2>/dev/null | head -n 1)"
OVMF_VARS="$(ls /usr/share/OVMF/OVMF_VARS_4M.fd /usr/share/OVMF/OVMF_VARS.fd 2>/dev/null | head -n 1)"
test -n "${OVMF_CODE}" && test -n "${OVMF_VARS}"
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

install_to_drive() {
    local image="$1"
    shift
    if ! sudo podman image exists "${image}"; then
        echo "::group::Fetch ${image}"
        if podman image exists "${image}" 2>/dev/null; then
            podman save "${image}" | sudo podman load
        else
            sudo podman pull "${image}"
        fi
        echo "::endgroup::"
    fi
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
        --karg systemd.wants=sshd.service \
        --karg systemd.mask=nokaze-first-boot-apps.service \
        "$@" \
        /output/disk.raw
    echo "::endgroup::"
}

start_vm() {
    cp -f "${OVMF_VARS}" "${WORK}/vars.fd"
    sudo rm -f "${SERIAL}" "${WORK}/monitor.sock" "${WORK}/qemu.pid"
    sudo qemu-system-x86_64 \
        -enable-kvm -cpu host -smp 4 -m 6144 -machine q35 \
        -drive if=pflash,format=raw,readonly=on,file="${OVMF_CODE}" \
        -drive if=pflash,format=raw,file="${WORK}/vars.fd" \
        -drive if=virtio,format=raw,cache=unsafe,file="${DISK}" \
        -netdev "user,id=net0,hostfwd=tcp:127.0.0.1:${SSH_PORT}-:22" -device virtio-net-pci,netdev=net0 \
        -device virtio-vga -display none \
        -smbios "type=11,value=io.systemd.credential.binary:ssh.authorized_keys.root=$(base64 -w 0 "${WORK}/key.pub")" \
        -monitor "unix:${WORK}/monitor.sock,server,nowait" \
        -serial "file:${SERIAL}" \
        -daemonize -pidfile "${WORK}/qemu.pid"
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
# let the sign-in screen start and sign that account in.
create_account_and_sign_in() {
    vm bash -s <<VM
set -u
id ${TEST_USER} >/dev/null 2>&1 || useradd --create-home --groups wheel --comment "Test Person" --shell /bin/bash ${TEST_USER}
echo '${TEST_USER}:reimei-test' | chpasswd
mkdir -p /etc/plasmalogin.conf.d /etc/sddm.conf.d
printf '[Autologin]\nUser=${TEST_USER}\nSession=plasma.desktop\nRelogin=false\n' > /etc/plasmalogin.conf.d/90-image-test.conf
cp /etc/plasmalogin.conf.d/90-image-test.conf /etc/sddm.conf.d/90-image-test.conf
touch /etc/reimei-first-start-done /etc/plasma-setup-done
systemctl kill reimei-first-start.service plasma-setup.service 2>/dev/null
sleep 4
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
}

trap 'stop_vm; sudo podman rm -f reimei-test-registry >/dev/null 2>&1 || :' EXIT

### A new PC ###################################################################

new_pc() {
    install_to_drive "${IMAGE}"
    start_vm
    wait_for_vm 600 || { failed=1; return 0; }

    # Before any account exists, Reimei's own first-start screens are up
    sleep 40
    screenshot "1-first-start"
    echo "First start (no account yet):"
    local state
    state="$(vm systemctl is-active reimei-first-start.service 2>/dev/null || :)"
    if [[ "${state}" == activating || "${state}" == active ]]; then
        echo "  ok    Reimei's first-start screens are running"
    else
        echo "  FAIL  Reimei's first-start screens are not running"
        failed=1
        vm 'journalctl -b --no-pager -u reimei-first-start.service | tail -n 40' 2>&1 | cut -c1-220 || :
    fi

    create_account_and_sign_in
    wait_for_desktop
    screenshot "2-first-sign-in"
    if vm pgrep -u "${TEST_USER}" -f nokaze-setup >/dev/null 2>&1; then
        echo "  ok    Reimei Setup opened at the first sign-in"
    else
        echo "  FAIL  Reimei Setup did not open at the first sign-in"
        failed=1
    fi
    vm pkill -u "${TEST_USER}" -f nokaze-setup || :
    sleep 8
    screenshot "3-desktop"

    checks system "${GRAPHICS}"
    checks desktop "${TEST_USER}"
}

### A PC that is already in use ################################################

moved_pc() {
    # As the Reimei installer leaves it: following the public update address
    local had_it=0
    sudo podman image exists "${FROM}" && had_it=1
    install_to_drive "${FROM}" --target-imgref "${UPDATE_ADDRESS}" \
        --karg systemd.mask=bazzite-flatpak-manager.service
    # It is on the virtual drive now; the copy on this machine only takes room
    ((had_it)) || sudo podman rmi "${FROM}" >/dev/null 2>&1 || :
    start_vm
    wait_for_vm 900 || { failed=1; return 0; }
    sleep 40
    screenshot "1-before-first-start"

    echo "::group::The PC before the update"
    vm 'cat /usr/lib/os-release; echo; bootc status; echo; uname -r; echo; ls /etc/bazzite 2>/dev/null; cat /proc/cmdline' 2>&1 | cut -c1-220 || :
    echo "::endgroup::"

    create_account_and_sign_in
    wait_for_desktop
    vm pkill -u "${TEST_USER}" -f nokaze-setup || :
    sleep 5
    screenshot "2-before-desktop"

    echo "::group::Use the PC a little: a document, a PC name, an app"
    vm bash -s <<VM || failed=1
set -u
home="\$(getent passwd ${TEST_USER} | cut -d: -f6)"
install -d -o ${TEST_USER} -g ${TEST_USER} "\${home}/Documents"
printf 'written before the update' > "\${home}/Documents/kept.txt"
chown ${TEST_USER}: "\${home}/Documents/kept.txt"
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

    echo "Restart into the new system:"
    if ! restart_vm; then
        echo "  FAIL  the PC did not come back after the update"
        failed=1
        return 0
    fi
    echo "  ok    the PC restarted"
    wait_for_desktop
    vm pkill -u "${TEST_USER}" -f nokaze-setup || :
    sleep 5
    screenshot "3-after-desktop"

    checks system "${GRAPHICS}"
    checks moved "${TEST_USER}"
    checks desktop "${TEST_USER}"

    echo "::group::Reimei's updater on the moved PC"
    # Run once by hand: it must find the system up to date and update the apps
    if vm /usr/libexec/reimei-update --force 2>&1 | cut -c1-220; then
        echo "  ok    the updater ran"
    else
        echo "  FAIL  the updater reported a problem"
        failed=1
    fi
    echo "::endgroup::"

    echo "::group::The PC after the update"
    vm 'bootc status; echo; cat /proc/cmdline; echo; journalctl -b --no-pager -u reimei-migrate.service | tail -n 20' 2>&1 | cut -c1-220 || :
    echo "::endgroup::"
}

if [[ -n "${FROM}" ]]; then
    moved_pc
else
    new_pc
fi

show_serial 60
stop_vm

if ((failed)); then
    echo "::error title=Image test::${FROM:+Update from ${FROM}: }the image did not pass. Look for FAIL above."
    exit 1
fi
echo "Image test passed."
