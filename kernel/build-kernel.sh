#!/bin/bash
# Builds Reimei's kernel packages from Fedora's own kernel source package.
#
# Run as root inside a Fedora container of the release Reimei is based on:
#   podman run --rm -v "$PWD":/work:ro -v /somewhere/out:/out -v /somewhere/build:/build \
#       quay.io/fedora/fedora:45 /work/kernel/build-kernel.sh
#
# What it does:
#   1. downloads Fedora's current kernel source package (kernel-*.src.rpm)
#   2. gives it the build id ".reimei<N>" (N is in kernel/REVISION)
#   3. adds the scheduler patch from kernel/patches that fits this kernel version
#   4. adds Reimei's configuration (kernel/reimei.config)
#   5. builds it with Fedora's own spec file, so the result is Fedora's normal
#      set of kernel packages, only named 7.x.y-NNN.reimeiN.fcNN
# The packages and a small "info" file land in /out.
#
# "build-kernel.sh version" only prints the version Fedora offers right now
# (used by the workflow to decide whether a new build is needed).

set -euo pipefail

HERE="$(dirname "$(readlink -f "$0")")"
OUT="${OUT:-/out}"
BUILD="${BUILD:-/build}"
TOP="${BUILD}/rpmbuild"
REVISION="$(tr -d '[:space:]' < "${HERE}/REVISION")"
BUILDID=".reimei${REVISION}"

fedora_kernel_version() {
    dnf -q repoquery --latest-limit=1 --arch=x86_64 --qf '%{VERSION}-%{RELEASE}\n' kernel-core 2>/dev/null | sort -V | tail -n 1
}

if [[ "${1:-}" == "version" ]]; then
    fedora_kernel_version
    exit 0
fi

echo "::group::Tools"
dnf -y install --setopt=install_weak_deps=False dnf5-plugins rpm-build patch cpio
echo "::endgroup::"

### 1. Fedora's kernel source package ##########################################

WANT="${KERNEL_VERSION:-$(fedora_kernel_version)}"
test -n "${WANT}"
echo "Fedora kernel to rebuild: ${WANT}"

echo "::group::Download and unpack the source package"
mkdir -p "${BUILD}/srpm" "${OUT}"
rm -rf "${TOP}"
dnf -y download --srpm --destdir "${BUILD}/srpm" "kernel-${WANT}"
SRPM="$(find "${BUILD}/srpm" -name "kernel-${WANT}.src.rpm" | head -n 1)"
test -f "${SRPM}"
# Only a source package signed with Fedora's key is used
# (the key that Fedora's own package repository is set up to trust).
FEDORA="$(rpm -E '%fedora')"
KEYS="$(
    {
        # The key files named in Fedora's own repository settings
        sed -n 's/^gpgkey *= *//p' /etc/yum.repos.d/fedora.repo /etc/yum.repos.d/fedora-updates.repo 2>/dev/null |
            tr ' ,' '\n\n' | sed -n 's|^file://||p' |
            sed -e "s/\$releasever/${FEDORA}/g" -e "s/\$basearch/x86_64/g" || true
        # and where Fedora's key package puts them
        ls /etc/pki/rpm-gpg/RPM-GPG-KEY-fedora-"${FEDORA}"-* \
            /usr/share/distribution-gpg-keys/fedora/RPM-GPG-KEY-fedora-"${FEDORA}"-primary 2>/dev/null || true
    } | while read -r key; do
        if [[ -f "${key}" ]]; then readlink -f "${key}"; fi
    done | sort -u
)"
# dnf has usually put that key in rpm's keyring already, when it installed
# the tools above. Adding it again does no harm.
while read -r key; do
    [[ -n "${key}" ]] || continue
    echo "Trusting ${key}"
    rpmkeys --import "${key}" || echo "rpm did not take ${key}; relying on the keys dnf added"
done <<< "${KEYS}"
rpmkeys --checksig "${SRPM}" | tee "${BUILD}/srpm/checksig" || true
if ! grep -qE ': digests signatures OK$' "${BUILD}/srpm/checksig"; then
    echo "::error::The kernel source package is not signed by a key this Fedora trusts"
    rpmkeys --checksig --verbose "${SRPM}" || true
    rpm -q gpg-pubkey || true
    ls -l /etc/pki/rpm-gpg/ /etc/yum.repos.d/ || true
    grep -H gpgkey /etc/yum.repos.d/*.repo || true
    exit 1
fi
rpm -i --define "_topdir ${TOP}" "${SRPM}"
SPEC="${TOP}/SPECS/kernel.spec"
test -f "${SPEC}"
echo "::endgroup::"

echo "::group::Install what the build needs"
dnf -y builddep "${SPEC}"
echo "::endgroup::"

### 2. Build id ################################################################

grep -qE '^# define buildid ' "${SPEC}"
sed -i -E "s/^# define buildid .*/%define buildid ${BUILDID}/" "${SPEC}"
grep -nE '^%define buildid ' "${SPEC}"

### 3. The scheduler patch #####################################################
# Unpack Fedora's source once, unchanged, and try Reimei's patches for this
# kernel series on it. The first one that fits exactly is used.

# Debug information stays on, as in Fedora's own build: without it Fedora's
# build switches off BTF, and with BTF goes sched_ext. The debug packages it
# produces are not used.
RPMBUILD=(rpmbuild --define "_topdir ${TOP}" --target x86_64
    --with baseonly --without debug --without doc
    --without perf --without tools --without bpftool --without selftests
    --without cross_headers --without ipaclones --without kabichk)

echo "::group::Unpack Fedora's source (unchanged)"
"${RPMBUILD[@]}" -bp "${SPEC}" > "${BUILD}/prep.log" 2>&1 || { tail -n 80 "${BUILD}/prep.log"; exit 1; }
TREE="$(find "${TOP}/BUILD" -maxdepth 5 -type f -name MAINTAINERS -printf '%h\n' | head -n 1)"
test -d "${TREE}/kernel/sched"
echo "Source tree: ${TREE}"
echo "::endgroup::"

SERIES="$(sed -E 's/^([0-9]+\.[0-9]+).*/\1/' <<< "${WANT}")"
PATCH=""
for candidate in $(find "${HERE}/patches" -name "${SERIES}-*.patch" | sort -r); do
    if patch -d "${TREE}" -p1 -F0 --dry-run -s < "${candidate}" > /dev/null 2>&1; then
        PATCH="${candidate}"
        break
    fi
    echo "Does not fit this kernel: $(basename "${candidate}")"
done
if [[ -z "${PATCH}" ]]; then
    echo "::error title=Reimei kernel::No scheduler patch in kernel/patches fits Fedora's kernel ${WANT}. Add one for the ${SERIES} series."
    exit 1
fi
echo "Scheduler patch: $(basename "${PATCH}")"
# Fedora's spec applies this file, when it is not empty, after its own patches
cat "${PATCH}" >> "${TOP}/SOURCES/linux-kernel-test.patch"

### 4. Reimei's configuration ##################################################

# Fedora's spec merges this file into its configuration for every build
{
    echo
    echo "# Reimei (kernel/reimei.config)"
    cat "${HERE}/reimei.config"
} >> "${TOP}/SOURCES/kernel-local"

# Unpack again, now with Reimei's patch and configuration, the way the real
# build will. Fedora's spec checks the configuration here, so a mistake shows
# up in minutes instead of after hours of compiling.
echo "::group::Unpack with Reimei's changes and check the configuration"
rm -rf "${TOP}/BUILD"
"${RPMBUILD[@]}" -bp "${SPEC}" > "${BUILD}/prep2.log" 2>&1 || { tail -n 120 "${BUILD}/prep2.log"; exit 1; }
TREE="$(find "${TOP}/BUILD" -maxdepth 5 -type f -name MAINTAINERS -printf '%h\n' | head -n 1)"
test -f "${TREE}/kernel/sched/bore.c"
PREPARED="$(find "${TREE}/configs" -name 'kernel-*-x86_64.config' ! -name '*debug*' ! -name '*rt*' | head -n 1)"
test -f "${PREPARED}"
echo "Prepared configuration: ${PREPARED}"
missing=0
while IFS= read -r line; do
    [[ "${line}" =~ ^(CONFIG_|#\ CONFIG_) ]] || continue
    if grep -qxF "${line}" "${PREPARED}"; then
        echo "  ok      ${line}"
    else
        echo "  MISSING ${line}"
        missing=1
    fi
done < "${HERE}/reimei.config"
echo "::endgroup::"
if (( missing )); then
    echo "::error title=Reimei kernel::Fedora's build did not take over kernel/reimei.config."
    exit 1
fi
if [[ "${1:-}" == "prepare" ]]; then
    echo "Stopping after the checks, as asked."
    exit 0
fi

### 5. Build ###################################################################

echo "::group::Build (this is the long part)"
df -h "${BUILD}" | tail -n 1
rm -rf "${TOP}/BUILD"
if ! "${RPMBUILD[@]}" -bb "${SPEC}" > "${BUILD}/build.log" 2>&1; then
    echo "::endgroup::"
    echo "::group::End of the build log"
    tail -n 300 "${BUILD}/build.log"
    echo "::endgroup::"
    echo "::error title=Reimei kernel::The kernel build failed. The end of its log is above."
    exit 1
fi
tail -n 5 "${BUILD}/build.log"
echo "::endgroup::"

### Collect ####################################################################

RELEASE="${WANT/%.fc*/}${BUILDID}.$(rpm -E 'fc%{fedora}').x86_64"
echo "Kernel release: ${RELEASE}"
rm -f "${OUT}"/*.rpm
for name in kernel kernel-core kernel-modules kernel-modules-core kernel-modules-extra kernel-devel kernel-devel-matched; do
    file="$(find "${TOP}/RPMS" -name "${name}-[0-9]*.rpm" | head -n 1)"
    if [[ -z "${file}" ]]; then
        echo "::error title=Reimei kernel::The build produced no ${name} package."
        exit 1
    fi
    cp -v "${file}" "${OUT}/"
done
test -f "${OUT}/kernel-core-${RELEASE/%.x86_64/}.x86_64.rpm"

# The finished configuration, for the checks below and for people to read
rpm2cpio "${OUT}"/kernel-core-*.rpm | cpio -i --quiet --to-stdout "./lib/modules/${RELEASE}/config" > "${OUT}/config"
test -s "${OUT}/config"

echo "::group::Checks on the finished configuration"
status=0
for line in CONFIG_SCHED_BORE=y CONFIG_PREEMPT=y CONFIG_PREEMPT_DYNAMIC=y CONFIG_NTSYNC=y CONFIG_HZ=1000 \
    CONFIG_DEBUG_INFO_BTF=y CONFIG_SCHED_CLASS_EXT=y CONFIG_MODULE_SIG=y; do
    if grep -qx "${line}" "${OUT}/config"; then
        echo "  ok      ${line}"
    else
        echo "  MISSING ${line} (have: $(grep -E "^(# )?${line%%=*}[= ]" "${OUT}/config" || echo nothing))"
        status=1
    fi
done
echo "::endgroup::"
if (( status )); then
    echo "::error title=Reimei kernel::The finished kernel configuration is not what Reimei asks for."
    exit 1
fi

{
    echo "release=${RELEASE}"
    echo "fedora_kernel=${WANT}"
    echo "patch=$(basename "${PATCH}")"
    echo "built=$(date -u +%Y-%m-%dT%H:%M:%SZ)"
} > "${OUT}/info"
cat "${OUT}/info"
ls -lh "${OUT}"
