#!/bin/bash
# Signs the drivers that were compiled in this image build (NVIDIA's), so that a
# PC with Secure Boot on loads them. Fedora's and Reimei's own kernel drivers
# already carry a signature the kernel knows.
#
# This is a build step of its own, after everything else: the signing key is only
# in the container while this script runs, and no downloaded program runs here.
#
# Files the build may hand in (see "build" in the Justfile):
#   /run/secrets/secure_boot_key     the private key (PEM). Without it the drivers
#                                    stay unsigned, which is fine for a PC that has
#                                    Secure Boot off.
#   /run/secrets/secure_boot_cert    the certificate that belongs to it (PEM)
#
# A PC trusts the certificate once it was enrolled there (reimei-secure-boot-key).

set -euo pipefail

KEY="${1:-/run/secrets/secure_boot_key}"
CERT="${2:-/run/secrets/secure_boot_cert}"
MODULES="${3:-/usr/lib/modules}"
TRUSTED="${4:-/usr/share/reimei/secure-boot}"

mapfile -t files < <(find "${MODULES}" -path '*/extra/*' -name '*.ko*' -type f | sort)
if ((${#files[@]} == 0)); then
    echo "No drivers were compiled for this image; nothing to sign."
    exit 0
fi
if [[ ! -s "${KEY}" ]]; then
    echo "::notice::No signing key: the ${#files[@]} compiled drivers stay unsigned and need Secure Boot off."
    exit 0
fi
test -s "${CERT}"

work="$(mktemp -d)"
trap 'rm -rf "${work}"' EXIT
chmod 0700 "${work}"

if [[ "$(openssl pkey -in "${KEY}" -pubout)" != "$(openssl x509 -in "${CERT}" -noout -pubkey)" ]]; then
    echo "The signing key does not belong to the certificate" >&2
    exit 1
fi
# The certificate has to be among those a PC can enrol. A test build signs with a
# key made for that one build and leaves its certificate there as well.
openssl x509 -in "${CERT}" -outform der -out "${work}/certificate.der"
known=0
for trusted in "${TRUSTED}"/*.der; do
    if [[ -f "${trusted}" ]] && cmp -s "${trusted}" "${work}/certificate.der"; then known=1; fi
done
if ((known == 0)); then
    [[ "$(openssl x509 -in "${CERT}" -noout -subject)" == *"throwaway"* ]]
    install -D -m 0644 "${work}/certificate.der" "${TRUSTED}/throwaway-test.der"
fi

python3 - "${KEY}" "${CERT}" "${work}" "${files[@]}" <<'PY'
import lzma
import os
import struct
import subprocess
import sys

key, certificate, work, *files = sys.argv[1:]
MARK = b"~Module signature appended~\n"

def openssl(*arguments):
    subprocess.run(["openssl", "cms", *arguments], check=True, stderr=subprocess.PIPE)

def split(data):
    """The driver, and its signature when it has one."""
    if not data.endswith(MARK):
        return data, None
    about = data[-len(MARK) - 12:-len(MARK)]
    length = struct.unpack(">I", about[8:])[0]
    end = len(data) - len(MARK) - 12
    return data[:end - length], data[end - length:end]

for path in files:
    packed = open(path, "rb").read()
    if path.endswith(".ko.xz"):
        unpack = lzma.decompress
        # what the kernel itself can unpack: a small window and the CRC32 check
        pack = lambda data: lzma.compress(data, check=lzma.CHECK_CRC32,
                                          filters=[{"id": lzma.FILTER_LZMA2, "preset": 6, "dict_size": 1 << 20}])
    elif path.endswith(".ko"):
        unpack = pack = lambda data: data
    else:
        sys.exit(f"{path}: an unexpected kind of file")
    driver, _ = split(unpack(packed))
    assert driver[:4] == b"\x7fELF", path

    plain, signature = f"{work}/driver", f"{work}/signature"
    open(plain, "wb").write(driver)
    # The same kind of signature as the kernel's own scripts/sign-file makes
    openssl("-sign", "-binary", "-noattr", "-nocerts", "-nosmimecap", "-md", "sha256", "-outform", "DER",
            "-signer", certificate, "-inkey", key, "-in", plain, "-out", signature)
    signed = open(signature, "rb").read()
    result = driver + signed + struct.pack(">BBBBBxxxI", 0, 0, 2, 0, 0, len(signed)) + MARK

    there = os.stat(path)
    new = path + ".new"
    with open(new, "wb") as out:
        out.write(pack(result))
    os.chmod(new, there.st_mode & 0o7777)
    os.chown(new, there.st_uid, there.st_gid)
    os.replace(new, path)

    # Read it back: the same driver, and a signature that fits the certificate
    again, found = split(unpack(open(path, "rb").read()))
    assert again == driver and found, path
    open(signature, "wb").write(found)
    openssl("-verify", "-binary", "-inform", "DER", "-in", signature, "-content", plain,
            "-certfile", certificate, "-nointern", "-noverify", "-out", os.devnull)
    print(f"signed {path}")
PY
echo "Signed ${#files[@]} drivers with: $(openssl x509 -in "${CERT}" -noout -subject)"
