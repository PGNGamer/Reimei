#!/usr/bin/env bash
# Compiles and installs Reimei's window frame: the title bar, its three buttons,
# the round corners and the shadow of every window.
#
# It is a small add-on to KDE's window manager and has to match the KWin and Qt
# in the image, so it is compiled here, inside the image build. The compiler and
# the headers are removed again afterwards.
#
# Runs once, from build.sh.

set -ouex pipefail

SOURCE="$(cd "$(dirname "$0")" && pwd)"
PLUGIN=/usr/lib64/qt6/plugins/org.kde.kdecoration3/org.reimei.frame.so

names() { rpm -qa --qf '%{NAME}.%{ARCH}\n' | sort -u; }

names > /tmp/frame-names-before
dnf5 install -y --setopt=install_weak_deps=False cmake gcc-c++ make \
    'cmake(KDecoration3)' 'cmake(KF6CoreAddons)' 'cmake(Qt6Core)' 'cmake(Qt6Gui)'

cmake -S "${SOURCE}" -B /tmp/window-frame -DCMAKE_BUILD_TYPE=Release -DCMAKE_INSTALL_PREFIX=/usr
cmake --build /tmp/window-frame --parallel "$(nproc)"
cmake --install /tmp/window-frame
rm -rf /tmp/window-frame

# Take away exactly the packages that came with the compiler
names > /tmp/frame-names-after
mapfile -t added < <(comm -13 /tmp/frame-names-before /tmp/frame-names-after)
if ((${#added[@]} > 0)); then
    dnf5 remove -y --no-autoremove "${added[@]}"
fi
names > /tmp/frame-names-after
left="$(comm -3 /tmp/frame-names-before /tmp/frame-names-after)"
if [[ -n "${left}" ]]; then
    echo "The packages are not the same as before compiling the window frame: ${left//$'\n'/ }" >&2
    exit 1
fi
rm -f /tmp/frame-names-before /tmp/frame-names-after

# Stop the build if the frame is missing or a library it needs is not there
test -f "${PLUGIN}"
missing="$(ldd "${PLUGIN}" | grep 'not found' || :)"
if [[ -n "${missing}" ]]; then
    echo "The window frame cannot load: ${missing}" >&2
    exit 1
fi
