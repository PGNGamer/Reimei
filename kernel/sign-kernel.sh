#!/bin/bash
# Signs Reimei's kernel for Secure Boot.
#
#   kernel/sign-kernel.sh PACKAGES OUT [CERTIFICATE]
#
# PACKAGES     folder with the kernel packages (kernel/out)
# OUT          folder for the result, emptied first:
#                vmlinuz          the kernel file to put in place of the packaged one
#                signer           "none", or "reimei <SHA-256 of the certificate>"
#                certificate.der  the certificate a PC has to enrol (only when signed)
# CERTIFICATE  Reimei's public certificate (PEM)
# KERNEL_SIGNING_KEY (environment)  the private key that belongs to it (PEM)
#
# Without a key the result is a kernel with no signature at all. That matters:
# Fedora's build recipe, used outside Fedora, may sign with a public test
# certificate that no PC trusts, which looks like a signed kernel and is not.
# Needs sbsigntool, rpm2cpio, cpio and openssl.

set -euo pipefail

PACKAGES="${1:?Usage: sign-kernel.sh PACKAGES OUT [CERTIFICATE]}"
OUT="${2:?Usage: sign-kernel.sh PACKAGES OUT [CERTIFICATE]}"
CERTIFICATE="${3:-}"

WORK="$(mktemp -d)"
trap 'rm -rf "${WORK}"' EXIT
chmod 0700 "${WORK}"

shopt -s nullglob
core=("${PACKAGES}"/kernel-core-[0-9]*.rpm)
shopt -u nullglob
(( ${#core[@]} == 1 )) || { echo "Expected one kernel-core package in ${PACKAGES}, found ${#core[@]}" >&2; exit 1; }

mkdir "${WORK}/package"
rpm2cpio "${core[0]}" | (cd "${WORK}/package" && cpio --quiet -idm '*/vmlinuz')
packaged="$(find "${WORK}/package" -type f -name vmlinuz)"
test -f "${packaged}"
cp "${packaged}" "${WORK}/vmlinuz"

echo "Signatures on the packaged kernel:"
sbverify --list "${WORK}/vmlinuz" 2>&1 | sed 's/^/  /'
# Take all of them off (the tool removes one at a time)
for _ in 1 2 3 4 5; do
    sbattach --remove "${WORK}/vmlinuz" >/dev/null 2>&1 || break
done
if ! sbverify --list "${WORK}/vmlinuz" 2>&1 | grep -q 'No signature table present'; then
    echo "The packaged kernel's own signature could not be removed" >&2
    exit 1
fi

rm -rf "${OUT}"
mkdir -p "${OUT}"

if [[ -z "${KERNEL_SIGNING_KEY:-}" ]]; then
    cp "${WORK}/vmlinuz" "${OUT}/vmlinuz"
    echo none > "${OUT}/signer"
    echo "No key given: the kernel is left without a signature."
    exit 0
fi

test -f "${CERTIFICATE}" || { echo "There is a signing key but no certificate (${CERTIFICATE:-none given})" >&2; exit 1; }
(umask 077; printf '%s\n' "${KERNEL_SIGNING_KEY}" > "${WORK}/key.pem")
if [[ "$(openssl pkey -in "${WORK}/key.pem" -pubout 2>/dev/null)" != "$(openssl x509 -in "${CERTIFICATE}" -noout -pubkey)" ]]; then
    echo "The signing key does not belong to ${CERTIFICATE}" >&2
    exit 1
fi
sbsign --key "${WORK}/key.pem" --cert "${CERTIFICATE}" --output "${OUT}/vmlinuz" "${WORK}/vmlinuz"
sbverify --cert "${CERTIFICATE}" "${OUT}/vmlinuz"
openssl x509 -in "${CERTIFICATE}" -outform der -out "${OUT}/certificate.der"
echo "reimei $(sha256sum "${OUT}/certificate.der" | cut -d' ' -f1)" > "${OUT}/signer"
echo "Signed: $(cat "${OUT}/signer")"
