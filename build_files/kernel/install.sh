#!/bin/bash
# Puts Reimei's kernel into the image while the image is being built.
#
# The image build runs this (as /ctx/kernel/install.sh) right after the package
# sources are set up and before any graphics driver is installed. The kernel
# packages come from the image named by KERNEL_IMAGE in the Containerfile, which
# the build copies to /ctx/kernel-image; another folder can be given as the
# first argument.
#
# It removes Fedora's kernel and installs Reimei's in its place, together with
# the kernel's build files (kernel-devel), which the rest of the image build
# needs to compile the NVIDIA driver for this kernel.
#
# It does not build the start-up image (initramfs): the image build does that
# for every kernel at its end.
#
# If there are no kernel packages, nothing is changed and Fedora's kernel stays,
# so an image build never depends on Reimei's kernel being available.

set -euo pipefail

RPMS="${1:-/ctx/kernel-image/rpms}"

shopt -s nullglob
core=("${RPMS}"/kernel-core-[0-9]*.rpm)
shopt -u nullglob
if (( ${#core[@]} == 0 )); then
    echo "No Reimei kernel packages in ${RPMS}: keeping the kernel this image already has."
    exit 0
fi

NEW="$(rpm -qp --qf '%{VERSION}-%{RELEASE}.%{ARCH}' "${core[0]}")"
echo "Installing Reimei kernel ${NEW}"

pick() { find "${RPMS}" -maxdepth 1 -name "$1-[0-9]*.rpm" | head -n 1; }

### 1. Swap the kernel #########################################################

# A kernel package normally builds its start-up image and boot entry when it is
# installed. Inside an image build those steps either fail or do the wrong
# thing, so they are switched off while the packages are swapped.
HOOKS=(/usr/lib/kernel/install.d/05-rpmostree.install /usr/lib/kernel/install.d/50-dracut.install)
restore_hooks() {
    for hook in "${HOOKS[@]}"; do
        [[ -f "${hook}.reimei-saved" ]] && mv -f "${hook}.reimei-saved" "${hook}"
    done
    return 0
}
trap restore_hooks EXIT
for hook in "${HOOKS[@]}"; do
    [[ -f "${hook}" ]] || continue
    mv -f "${hook}" "${hook}.reimei-saved"
    printf '#!/bin/sh\nexit 0\n' > "${hook}"
    chmod +x "${hook}"
done

OLD_PACKAGES="$(rpm -qa --qf '%{NAME}\n' | grep -E '^kernel(-core|-modules|-modules-core|-modules-extra|-devel|-devel-matched|-uki-virt)?$' || :)"
if [[ -n "${OLD_PACKAGES}" ]]; then
    echo "Removing: ${OLD_PACKAGES//$'\n'/ }"
    # shellcheck disable=SC2086
    rpm --erase --nodeps ${OLD_PACKAGES}
fi
# Anything the old kernel left behind (its start-up image, drivers built for it)
rm -rf /usr/lib/modules/*

dnf5 -y install --setopt=install_weak_deps=False \
    "$(pick kernel)" "$(pick kernel-core)" "$(pick kernel-modules)" \
    "$(pick kernel-modules-core)" "$(pick kernel-modules-extra)"
test -f "/usr/lib/modules/${NEW}/vmlinuz"

# The same kernel with Reimei's signature for Secure Boot, or with none at all
# (kernel/sign-kernel.sh). It goes in place of the packaged file, whose signature
# may be a test one that no PC trusts. The image says who signed its kernel:
# "none", or "reimei <SHA-256 of the certificate>". An image without this file
# has Fedora's kernel, signed by Fedora.
SIGNED="$(dirname "${RPMS}")/signed"
install -d /usr/share/reimei
if [[ -f "${SIGNED}/vmlinuz" ]]; then
    install -m 0755 "${SIGNED}/vmlinuz" "/usr/lib/modules/${NEW}/vmlinuz"
    install -m 0644 "${SIGNED}/signer" /usr/share/reimei/kernel-signer
    if [[ -f "${SIGNED}/certificate.der" ]]; then
        install -D -m 0644 "${SIGNED}/certificate.der" /usr/share/reimei/secure-boot/reimei.der
    fi
    # The checksum beside it is only read in FIPS mode; keep it true all the same
    hmac="/usr/lib/modules/${NEW}/.vmlinuz.hmac"
    if [[ -f "${hmac}" ]] && command -v sha512hmac >/dev/null; then
        (cd "/usr/lib/modules/${NEW}" && sha512hmac vmlinuz > "${hmac}")
    fi
else
    echo none > /usr/share/reimei/kernel-signer
fi
echo "Kernel signed by: $(cat /usr/share/reimei/kernel-signer)"

### 2. What the drivers need ###################################################

# The kernel's build files. The image build uses them afterwards to compile the
# drivers that live outside the kernel (NVIDIA's, through RPM Fusion's akmods)
# for this kernel, and removes them again when it is done.
dnf5 -y install --setopt=install_weak_deps=False "$(pick kernel-devel)" "$(pick kernel-devel-matched)"
test -d "/usr/src/kernels/${NEW}"

depmod -a "${NEW}"

echo "Kernel in this image: $(ls /usr/lib/modules)"
