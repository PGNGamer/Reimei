# Reimei
#
# Reimei is built directly on Fedora's own KDE desktop image. Everything else
# (Steam, Proton, graphics drivers, the Reimei desktop) is added by the scripts
# in build_files/.
#
# GRAPHICS picks which graphics driver the image carries:
#   amd-intel      AMD and Intel graphics (the drivers that are part of Linux)
#   nvidia         NVIDIA GTX 16-series and all RTX cards
#   nvidia-legacy  older NVIDIA: GTX 900 and 10 series (such as the GTX 960M)
# The GitHub workflow builds all three. A local `just build` uses the default.
ARG BASE_IMAGE=quay.io/fedora/fedora-kinoite:45

# Reimei's own kernel, when there is one: an image that holds its packages in
# /rpms. "scratch" (nothing) means the image keeps Fedora's kernel.
ARG KERNEL_IMAGE=scratch
FROM ${KERNEL_IMAGE} AS kernel

# Build scripts and system files, kept out of the final image
FROM scratch AS ctx
COPY build_files /
COPY system_files /system_files
COPY --from=kernel / /kernel-image
# The certificate of Reimei's own signing key (the public half)
COPY kernel/secure-boot /secure-boot

FROM ${BASE_IMAGE}

ARG GRAPHICS=amd-intel

RUN --mount=type=bind,from=ctx,source=/,target=/ctx \
    --mount=type=cache,dst=/var/cache \
    --mount=type=cache,dst=/var/log \
    --mount=type=tmpfs,dst=/tmp \
    GRAPHICS="${GRAPHICS}" bash /ctx/build.sh

# Sign the drivers compiled above. The signing key, when the build has one, is
# there for this step only and is not kept in the image.
RUN --mount=type=bind,from=ctx,source=/,target=/ctx \
    --mount=type=tmpfs,dst=/tmp \
    --mount=type=secret,id=secure_boot_key \
    --mount=type=secret,id=secure_boot_cert \
    bash /ctx/sign-modules.sh

# Check the finished image is a valid bootable image
RUN bootc container lint
