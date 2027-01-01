# Reimei
#
# BASE_IMAGE picks the Bazzite desktop (KDE) image this build starts from:
#   ghcr.io/ublue-os/bazzite:stable              AMD and Intel graphics
#   ghcr.io/ublue-os/bazzite-nvidia-open:stable  NVIDIA GTX 16-series and all RTX cards
#   ghcr.io/ublue-os/bazzite-nvidia:stable       older NVIDIA: GTX 900 and 10 series (such as the GTX 960M)
# The GitHub workflow builds all three. A local `just build` uses the default below.
ARG BASE_IMAGE=ghcr.io/ublue-os/bazzite:stable

# Build scripts and system files, kept out of the final image
FROM scratch AS ctx
COPY build_files /
COPY system_files /system_files

FROM ${BASE_IMAGE}

# Everything Reimei adds on top of Bazzite happens in build_files/build.sh
RUN --mount=type=bind,from=ctx,source=/,target=/ctx \
    --mount=type=cache,dst=/var/cache \
    --mount=type=cache,dst=/var/log \
    --mount=type=tmpfs,dst=/tmp \
    bash /ctx/build.sh

# Check the finished image is a valid bootable image
RUN bootc container lint
