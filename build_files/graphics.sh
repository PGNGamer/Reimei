#!/bin/bash
# The graphics driver of each Reimei image.
#
#   amd-intel       nothing to add: the AMD and Intel drivers are part of Linux and Mesa
#   nvidia          NVIDIA's current driver, for RTX and GTX 16-series and newer
#   nvidia-legacy   NVIDIA's 580 driver, for the GTX 900 and 10 series
#
# The NVIDIA driver comes from RPM Fusion, in two halves: the programs and
# libraries, and a kernel module. The module has to match the kernel exactly,
# so it is compiled here, inside the image build, for every kernel the image
# carries (Fedora's, or Reimei's own once that is switched on). The compiler
# and the kernel headers are removed again afterwards.
#
# Runs once, inside the image build, from build.sh.

set -ouex pipefail

GRAPHICS="${1:-${GRAPHICS:-amd-intel}}"

case "${GRAPHICS}" in
    amd-intel)
        echo "Graphics: AMD and Intel (drivers already in the system)"
        exit 0
        ;;
    nvidia)
        AKMOD=akmod-nvidia DRIVER=xorg-x11-drv-nvidia MODULE=nvidia SETTINGS=nvidia-settings
        # NVIDIA's open kernel module: the one NVIDIA itself recommends for these cards
        MODULE_LICENSE="Dual MIT/GPL" FLAVOUR_MACRO="%_with_kmod_nvidia_open 1"
        ;;
    nvidia-legacy)
        AKMOD=akmod-nvidia-580xx DRIVER=xorg-x11-drv-nvidia-580xx MODULE=nvidia-580xx SETTINGS=nvidia-settings-580xx
        # GTX 900 and 10 series only work with NVIDIA's closed kernel module. Without
        # this line the build would look at the graphics card of the build machine.
        MODULE_LICENSE="NVIDIA" FLAVOUR_MACRO="%_without_kmod_nvidia_detect 1"
        ;;
    *)
        echo "Unknown GRAPHICS value: ${GRAPHICS} (amd-intel, nvidia or nvidia-legacy)" >&2
        exit 1
        ;;
esac

mapfile -t KERNELS < <(find /usr/lib/modules -mindepth 2 -maxdepth 2 -name vmlinuz -printf '%h\n' | xargs -r -n 1 basename | sort -V)
((${#KERNELS[@]} > 0))
echo "Graphics: ${GRAPHICS}; building the ${MODULE} kernel module for: ${KERNELS[*]}"

rpm -qa --qf '%{NAME}.%{ARCH}\n' | sort -u > /tmp/packages-before

### 1. What the compile needs #################################################

# Kernel headers for each kernel (Reimei's kernel brings its own)
for kernel in "${KERNELS[@]}"; do
    if [[ ! -e "/usr/src/kernels/${kernel}/Makefile" ]]; then
        dnf5 install -y "kernel-devel-${kernel}"
    fi
    test -e "/usr/src/kernels/${kernel}/Makefile"
done

# akmods is Fedora's tool that compiles such a module and wraps it in a package.
# On an installed PC it would compile at the moment the driver is installed;
# here that step is held back (the two lines below) and done by hand in part 3,
# once for each kernel, where its result can be checked.
dnf5 install -y akmods
cp -a /usr/sbin/akmods-ostree-post /tmp/akmods-ostree-post.original
printf '#!/bin/sh\nexit 0\n' > /usr/sbin/akmods-ostree-post

echo "${FLAVOUR_MACRO}" > /etc/rpm/macros.reimei-nvidia

### 2. The driver #############################################################
# The module's source, NVIDIA's programs and libraries (64-bit, and 32-bit for
# older games), CUDA and video encoding (NVENC, used by OBS and Steam's
# recording), power management, the settings app, and video decoding in browsers.

wanted=("${AKMOD}" "${DRIVER}" "${DRIVER}-libs.i686" "${DRIVER}-cuda" "${DRIVER}-cuda-libs.i686" "${DRIVER}-power" "${SETTINGS}" libva-nvidia-driver)
if ! dnf5 install -y "${wanted[@]}" 2>&1 | tee /tmp/nvidia-install.log; then
    # One of the packages' own install steps reported a problem. That is only
    # acceptable if every package is in place all the same; the compile and the
    # checks below then decide.
    echo "::warning title=NVIDIA driver (${GRAPHICS})::The package install reported a problem; see the lines below in the build log."
    grep -n -i -E 'scriptlet|error|fail' /tmp/nvidia-install.log | tail -n 40 || :
fi
for package in "${wanted[@]}"; do
    rpm -q "${package}"
done
rm -f /tmp/nvidia-install.log

# The driver's install step may have started a compile of its own in the
# background. Let it finish, so two do not run at once.
for _ in $(seq 1 600); do
    pgrep -f 'akmods|akmodsbuild|rpmbuild' >/dev/null || break
    sleep 2
done

### 3. Compile the module for every kernel ####################################

for kernel in "${KERNELS[@]}"; do
    if ! akmods --force --kernels "${kernel}" --kmod "${MODULE}"; then
        echo "::error title=NVIDIA driver (${GRAPHICS})::The kernel module did not compile for ${kernel}."
        for log in /var/cache/akmods/*/*.failed.log; do
            [[ -f "${log}" ]] || continue
            echo "--- ${log}"
            tail -n 120 "${log}"
        done
        exit 1
    fi
    # It is there, it is the wanted kind, and it was made for this kernel
    module_file="$(find "/usr/lib/modules/${kernel}/extra" -name 'nvidia.ko*' | head -n 1)"
    test -n "${module_file}"
    license="$(modinfo -F license "${module_file}")"
    vermagic="$(modinfo -F vermagic "${module_file}")"
    echo "${module_file}: version $(modinfo -F version "${module_file}"), license ${license}, for ${vermagic%% *}"
    [[ "${license}" == "${MODULE_LICENSE}" ]]
    [[ "${vermagic%% *}" == "${kernel}" ]]
    for part in nvidia-modeset nvidia-drm nvidia-uvm; do
        test -n "$(find "/usr/lib/modules/${kernel}/extra" -name "${part}.ko*" | head -n 1)"
    done
    depmod -a "${kernel}"
done
rpm -qa | grep -E '^kmod-nvidia' | sort

### 4. Take the compiler out again ############################################

cp -a /tmp/akmods-ostree-post.original /usr/sbin/akmods-ostree-post
rm -f /tmp/akmods-ostree-post.original /etc/rpm/macros.reimei-nvidia
mapfile -t headers < <(rpm -qa --qf '%{NAME}-%{VERSION}-%{RELEASE}.%{ARCH}\n' 'kernel-devel*')
dnf5 remove -y "${AKMOD}" akmods "${headers[@]}"
rm -rf /var/cache/akmods/* /var/log/akmods/* /usr/src/akmods
# the account the compile ran under
userdel akmods 2>/dev/null || :
groupdel akmods 2>/dev/null || :

# Nothing that was in the image before may have gone missing with them
rpm -qa --qf '%{NAME}.%{ARCH}\n' | sort -u > /tmp/packages-after
gone="$(comm -23 /tmp/packages-before /tmp/packages-after)"
if [[ -n "${gone}" ]]; then
    echo "Removing the compiler also removed: ${gone//$'\n'/ }" >&2
    exit 1
fi
echo "::group::Packages the ${GRAPHICS} image has on top of the AMD/Intel one"
comm -13 /tmp/packages-before /tmp/packages-after | paste -sd ' '
echo "::endgroup::"
rm -f /tmp/packages-before /tmp/packages-after
for kernel in "${KERNELS[@]}"; do
    test -n "$(find "/usr/lib/modules/${kernel}/extra" -name 'nvidia.ko*' | head -n 1)"
done
rpm -q "${DRIVER}" "${DRIVER}-libs.i686"

### 5. Start with NVIDIA's driver, not the built-in one #######################
# Linux has basic NVIDIA drivers of its own (nouveau, nova). With NVIDIA's
# driver installed they must stay out of the way. On an ordinary Fedora the
# driver package sets this at install time; an image carries it as boot options.

install -d /usr/lib/bootc/kargs.d
cat > /usr/lib/bootc/kargs.d/10-reimei-nvidia.toml <<'KARGS'
kargs = ["rd.driver.blacklist=nouveau,nova_core", "modprobe.blacklist=nouveau,nova_core"]
KARGS
cat > /usr/lib/modprobe.d/reimei-nvidia.conf <<'MODPROBE'
# Reimei: NVIDIA's own driver is installed; keep Linux's basic ones from loading
blacklist nouveau
blacklist nova_core
MODPROBE
