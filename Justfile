# Recipes for building Reimei by hand. "just" is a small command runner
# (https://just.systems); GitHub runs the same recipes in .github/workflows/build.yml.
#
#   just build                                  the AMD/Intel image, as localhost/reimei:latest
#   just build reimei-nvidia latest nvidia      the image with the current NVIDIA driver
#   just rechunk reimei latest                  split the image into layers that update in small pieces
#   just test localhost/reimei:latest           install it into a virtual PC and check it (needs KVM)
#
# Needs podman. Building takes 15 to 30 minutes and about 40 GB of disk.

image := "reimei"
# "sudo podman" on GitHub, where the tests need the image in root's storage
podman := env("PODMAN", "podman")
tag := "latest"
# The company that makes Reimei, and where its source is
vendor := "Kuraboshi"
source := "https://github.com/PGNGamer/Reimei"
description := "Reimei: a gaming desktop for Windows and Linux games"

[private]
default:
    @just --list

# Build one image. graphics is amd-intel, nvidia or nvidia-legacy.
build name=image tag=tag graphics="amd-intel":
    #!/usr/bin/env bash
    set -euo pipefail
    args=(--build-arg "GRAPHICS={{ graphics }}")
    # BASE_IMAGE, when set, replaces the Fedora image named in the Containerfile
    if [[ -n "${BASE_IMAGE:-}" ]]; then
        args+=(--build-arg "BASE_IMAGE=${BASE_IMAGE}")
    fi
    # Reimei's own kernel: KERNEL_IMAGE when set, otherwise the image named on
    # the first line of kernel/image once that file exists. Neither: Fedora's kernel.
    kernel_image="${KERNEL_IMAGE:-}"
    if [[ -z "${kernel_image}" && -f kernel/image ]]; then
        kernel_image="$(head -n 1 kernel/image | tr -d '[:space:]')"
    fi
    if [[ -n "${kernel_image}" ]]; then
        echo "Kernel packages from ${kernel_image}"
        args+=(--build-arg "KERNEL_IMAGE=${kernel_image}")
    fi
    # Signing key and certificate for the NVIDIA driver (build_files/sign-modules.sh):
    # the folder named by SECURE_BOOT_KEYS, holding key.pem and cert.pem. Without it
    # the driver is not signed.
    if [[ -n "${SECURE_BOOT_KEYS:-}" ]]; then
        args+=(--secret "id=secure_boot_key,src=${SECURE_BOOT_KEYS}/key.pem" --secret "id=secure_boot_cert,src=${SECURE_BOOT_KEYS}/cert.pem")
    fi
    version="$(date -u +%Y%m%d)"
    if commit="$(git rev-parse --short HEAD 2>/dev/null)" && [[ -z "$(git status --porcelain 2>/dev/null)" ]]; then
        version+=".${commit}"
    fi
    args+=(
        --label "org.opencontainers.image.title=Reimei ({{ graphics }})"
        --label "org.opencontainers.image.description={{ description }}"
        --label "org.opencontainers.image.vendor={{ vendor }}"
        --label "org.opencontainers.image.source={{ source }}"
        --label "org.opencontainers.image.url={{ source }}"
        --label "org.opencontainers.image.version=${version}"
        --label "org.opencontainers.image.created=$(date -u +%Y-%m-%dT%H:%M:%SZ)"
    )
    {{ podman }} build "${args[@]}" --pull=newer --tag "{{ name }}:{{ tag }}" --file Containerfile .

# Split a built image into layers by content, so that an update only downloads
# the parts that changed. Uses chunkah (https://github.com/coreos/chunkah) the
# way its README describes for bootable images.
rechunk name=image tag=tag:
    #!/usr/bin/env bash
    set -euo pipefail
    out="$(mktemp -d ./_rechunk_XXXXXX)"
    trap 'rm -rf "${out}" 2>/dev/null || sudo rm -rf "${out}"' EXIT
    {{ podman }} inspect "{{ name }}:{{ tag }}" > "${out}/config.json"
    # For PCs with Secure Boot on: would they start this kernel? (reimei-secure-boot-check)
    signer="$({{ podman }} run --rm --network none --entrypoint cat "{{ name }}:{{ tag }}" /usr/share/reimei/kernel-signer)"
    [[ "${signer}" =~ ^(fedora|none|[0-9a-f]{64})$ ]]
    {{ podman }} run --rm \
        --mount=type=image,src="{{ name }}:{{ tag }}",dest=/chunkah \
        -v "${PWD}/${out#./}:/run/out:Z" \
        quay.io/coreos/chunkah:latest build \
        --config /run/out/config.json \
        --prune /sysroot/ --max-layers 128 \
        --label ostree.commit- --label ostree.final-diffid- \
        --label "org.reimei.kernel-signer=${signer}" \
        --compressed \
        --output oci:/run/out/image
    chunked="$({{ podman }} pull "oci:${out}/image")"
    {{ podman }} tag "${chunked}" "{{ name }}:{{ tag }}"
    [[ "$({{ podman }} image inspect "{{ name }}:{{ tag }}" --format '{{{{ index .Labels "org.reimei.kernel-signer" }}')" == "${signer}" ]]
    {{ podman }} image inspect "{{ name }}:{{ tag }}" --format '{{{{ len .RootFS.Layers }} layers'

# Install an image into a virtual PC, start it and check it (see tests/image-test.sh)
test image_ref=("localhost/" + image + ":" + tag):
    tests/image-test.sh "{{ image_ref }}"
