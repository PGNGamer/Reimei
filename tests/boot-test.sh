#!/bin/bash
# Starts a freshly built Reimei image in a virtual PC and checks that it gets
# to its normal running state.
#
#   tests/boot-test.sh localhost/reimei:latest
#
# It installs the image onto an empty virtual drive the same way a real install
# does (bootc install), starts that drive in QEMU, and reads what the PC prints
# on its serial port. Nothing is added to the image for the test. It checks:
#   1. the system reaches its running state (no emergency shell, no kernel panic)
#   2. if the image carries Reimei's own kernel (".reimei" in its version):
#      the BORE scheduler is in it and instant task switching is on
# An image that still has Fedora's kernel passes on point 1 alone.
# Set REQUIRE_REIMEI_KERNEL=1 to fail when the kernel is not Reimei's.
# Needs a Linux machine with KVM, podman and sudo. Used by the build workflows.

set -euo pipefail

IMAGE="${1:?Usage: boot-test.sh <image>}"
WORK="${BOOT_TEST_DIR:-$(mktemp -d /var/tmp/reimei-boot-test.XXXXXX)}"
BOOT_SECONDS="${BOOT_SECONDS:-420}"
DISK="${WORK}/disk.raw"
LOG="${WORK}/serial.log"

mkdir -p "${WORK}"
echo "Boot test of ${IMAGE} in ${WORK}"

### Tools ######################################################################

if ! command -v qemu-system-x86_64 >/dev/null || ! ls /usr/share/OVMF/OVMF_CODE*.fd >/dev/null 2>&1; then
    sudo apt-get update -qq
    sudo apt-get install -y -qq --no-install-recommends qemu-system-x86 ovmf
fi
# The first of these files that exists; names differ between Ubuntu releases.
first_file() {
    local file
    for file in "$@"; do
        if [[ -f "${file}" ]]; then echo "${file}"; return 0; fi
    done
    echo "None of these files exist: $*" >&2
    return 1
}
OVMF_CODE="$(first_file /usr/share/OVMF/OVMF_CODE_4M.fd /usr/share/OVMF/OVMF_CODE.fd)"
OVMF_VARS="$(first_file /usr/share/OVMF/OVMF_VARS_4M.fd /usr/share/OVMF/OVMF_VARS.fd)"
test -e /dev/kvm || { echo "This machine has no KVM; the boot test cannot run here." >&2; exit 1; }

### Install the image onto a virtual drive #####################################

# The image was built without root; installing needs root, so copy it across.
if ! sudo podman image exists "${IMAGE}"; then
    echo "::group::Copy the image to root's storage"
    podman save "${IMAGE}" | sudo podman load
    echo "::endgroup::"
fi

echo "::group::Install onto the virtual drive"
rm -f "${DISK}"
truncate -s 40G "${DISK}"
# console=ttyS0 and the two options after it only make the PC print what it is
# doing to the serial port, so the checks below have something to read.
sudo podman run --rm --privileged --pid=host \
    --security-opt label=type:unconfined_t \
    -v /dev:/dev \
    -v /var/lib/containers:/var/lib/containers \
    -v "${WORK}:/output" \
    "${IMAGE}" \
    bootc install to-disk --generic-image --via-loopback --wipe \
    --filesystem btrfs \
    --karg console=ttyS0,115200 --karg ignore_loglevel --karg systemd.show_status=1 \
    /output/disk.raw
echo "::endgroup::"

### Start it ####################################################################

seen() { grep -qaE "$1" "${LOG}" 2>/dev/null; }

# The login prompt counts too. On a PC that has no account yet, the desktop's
# first-start screens hold the last "Reached target" lines back until somebody
# has gone through them, so those lines never come in this test.
RUNNING='Reached target .*(Graphical Interface|Multi-User System)|[A-Za-z0-9.-]+ login:'
KERNEL='Linux version [^ ]+'
PREEMPT='Dynamic Preempt: full'
SCHEDULER='BORE CPU Scheduler modification [0-9.]+'
BROKEN='emergency mode|Kernel panic|dracut-emergency|Failed to start (Switch Root|Initrd)'

boot_once() {
    cp -f "${OVMF_VARS}" "${WORK}/vars.fd"
    sudo rm -f "${LOG}"
    sudo qemu-system-x86_64 \
        -enable-kvm -cpu host -smp 2 -m 4096 -machine q35 \
        -drive if=pflash,format=raw,readonly=on,file="${OVMF_CODE}" \
        -drive if=pflash,format=raw,file="${WORK}/vars.fd" \
        -drive if=virtio,format=raw,file="${DISK}" \
        -netdev user,id=net0 -device virtio-net-pci,netdev=net0 \
        -display none -monitor none -serial "file:${LOG}" &
    local qemu=$! waited=0
    while (( waited < BOOT_SECONDS )) && sudo kill -0 "${qemu}" 2>/dev/null; do
        sleep 5
        waited=$((waited + 5))
        if seen "${BROKEN}"; then break; fi
        if seen "${RUNNING}"; then sleep 10; break; fi
    done
    echo "Stopped watching after ${waited} s"
    sudo pkill -f "file=${DISK}" || :
    wait "${qemu}" 2>/dev/null || :
    sudo chmod a+r "${LOG}" 2>/dev/null || :
}

check() {
    local label="$1" pattern="$2"
    if seen "${pattern}"; then
        echo "  ok      ${label}: $(grep -aoE -m 1 "${pattern}" "${LOG}")"
    else
        echo "  MISSING ${label}"
        failed=1
    fi
}

for attempt in 1 2; do
    echo "::group::Start the virtual PC (attempt ${attempt})"
    boot_once
    echo "Last lines from the PC:"
    tail -n 25 "${LOG}" 2>/dev/null | cut -c1-200 || :
    echo "::endgroup::"

    failed=0
    echo "Result of attempt ${attempt}:"
    check "reached its running state" "${RUNNING}"
    version="$(grep -aoE -m 1 "${KERNEL}" "${LOG}" 2>/dev/null | awk '{ print $3 }' || :)"
    echo "  kernel  ${version:-unknown}"
    if [[ "${version}" == *.reimei* ]]; then
        check "game scheduler (BORE)" "${SCHEDULER}"
        check "instant task switching" "${PREEMPT}"
    elif [[ "${REQUIRE_REIMEI_KERNEL:-0}" == "1" ]]; then
        echo "  MISSING Reimei's own kernel"
        failed=1
    else
        echo "  note    this image runs Fedora's kernel; the Reimei kernel checks are skipped"
    fi
    # Shown, not judged: a service that did not start, by name
    grep -aoE 'Failed to start .*' "${LOG}" 2>/dev/null | sort -u | head -n 20 | cut -c1-160 | sed 's/^/  note    /' || :
    if seen "${BROKEN}"; then
        echo "  BROKEN  $(grep -aoE -m 1 "${BROKEN}" "${LOG}")"
        failed=1
    fi
    (( failed )) || break
done

echo "::group::Kernel version, command line and scheduler lines"
grep -aE -m 3 'Kernel command line|Command line:' "${LOG}" | cut -c1-400 || :
grep -aE 'BORE|Dynamic Preempt|Linux version' "${LOG}" | head -n 20 | cut -c1-300 || :
echo "::endgroup::"

if (( failed )); then
    echo "::group::Last 200 lines from the PC"
    tail -n 200 "${LOG}" 2>/dev/null | cut -c1-240 || :
    echo "::endgroup::"
    echo "::error title=Boot test::The image did not pass the boot test. The full serial log is in ${LOG}."
    exit 1
fi
echo "Boot test passed."
