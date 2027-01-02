#!/bin/bash
# The system under Reimei.
#
# Reimei starts from Fedora's own KDE desktop image (fedora-kinoite) and adds
# the gaming parts here, each from the project that makes it:
#
#   Steam, video codecs, NVIDIA driver   RPM Fusion (rpmfusion.org)
#   gamescope, MangoHud, GameMode ...    Fedora
#   umu-launcher (runs Windows programs) Open Wine Components, from its GitHub releases
#   GE-Proton, Firefox                   fetched in build.sh, from GloriousEggroll and Mozilla
#   apps                                 Flathub
#
# Runs once, inside the image build, before build.sh does the Reimei parts.
# The graphics driver for each image is in graphics.sh.

set -ouex pipefail

FEDORA="$(rpm -E %fedora)"

# Removes packages only when nothing else in the image needs them
drop_packages() {
    local present=() name
    for name in "$@"; do
        if rpm -q "${name}" >/dev/null 2>&1; then present+=("${name}"); fi
    done
    ((${#present[@]})) || return 0
    if rpm -e --test "${present[@]}" 2>/dev/null; then
        rpm -e "${present[@]}"
    else
        for name in "${present[@]}"; do
            if rpm -e --test "${name}" 2>/dev/null; then
                rpm -e "${name}"
            else
                echo "Keeping ${name}: another package needs it"
            fi
        done
    fi
}

### Downloads during the build ################################################
# Fedora and RPM Fusion hand out a different download mirror each time, and now
# and then a very slow one (one build spent 14 minutes on a single package).
# For the length of the build: give up on a mirror that stays under 250 KB a
# second for 30 seconds and carry on from the next one. build.sh removes this
# file at the end, so an installed PC keeps the normal settings.
mkdir -p /etc/dnf/libdnf5.conf.d
cat > /etc/dnf/libdnf5.conf.d/80-reimei-build.conf <<'DNF'
[main]
minrate=250k
timeout=30
DNF

### A. Where packages come from ###############################################
# Fedora's own repositories are already set up in the base image. RPM Fusion is
# the community repository for what Fedora does not ship itself (Steam, full
# video codecs, the NVIDIA driver). Its two setup packages are checked against
# RPM Fusion's signing keys, which Fedora ships in distribution-gpg-keys.

dnf5 install -y distribution-gpg-keys
for part in free nonfree; do
    package="/tmp/rpmfusion-${part}-release.rpm"
    curl -fL --retry 3 -o "${package}" \
        "https://mirrors.rpmfusion.org/${part}/fedora/rpmfusion-${part}-release-${FEDORA}.noarch.rpm"
    rpmkeys --import "/usr/share/distribution-gpg-keys/rpmfusion/RPM-GPG-KEY-rpmfusion-${part}-fedora-${FEDORA}"
    checked="$(rpmkeys --checksig --verbose "${package}")"
    echo "${checked}"
    # A signature made with that key, and nothing that failed
    [[ "${checked}" == *"signature, key fingerprint"*": OK"* ]]
    [[ "${checked}" != *"NOT OK"* && "${checked}" != *"NOKEY"* && "${checked}" != *"BAD"* ]]
done
dnf5 install -y /tmp/rpmfusion-free-release.rpm /tmp/rpmfusion-nonfree-release.rpm
rm -f /tmp/rpmfusion-*-release.rpm
drop_packages distribution-gpg-keys

# Fedora's image carries switched-off entries for a few outside repositories
# (Google Chrome, and RPM Fusion's Steam and NVIDIA parts on their own). The
# full RPM Fusion above replaces them.
drop_packages fedora-workstation-repositories

### B. Reimei's own kernel, when there is one #################################
# kernel/install.sh swaps Fedora's kernel for Reimei's. It is part of the
# kernel work and does nothing until that kernel is published and switched on
# (see the Containerfile). It has to run before any driver is built.

if [[ -f /ctx/kernel/install.sh ]]; then
    bash /ctx/kernel/install.sh /ctx/kernel-image/rpms
fi

### C. Games ##################################################################

# Steam, with the 32-bit libraries it and older games need, and the rules that
# let controllers and VR headsets work without root.
dnf5 install -y steam steam-devices

# gamescope  Valve's game window manager (upscaling, HDR, frame limiting)
# MangoHud   FPS and temperature overlay      vkBasalt  sharpening and colour filters
# GameMode   tells the system a game is running
# The .i686 ones are for 32-bit games.
dnf5 install -y gamescope mangohud mangohud.i686 vkBasalt vkBasalt.i686 gamemode gamemode.i686

# Useful extras that are left out without stopping the build if Fedora drops one:
# Vulkan and video-decoding test tools, AppImage support, and Distrobox.
dnf5 install -y --skip-unavailable vulkan-tools libva-utils fuse fuse-libs distrobox

# umu-launcher runs Windows programs with Proton outside Steam. "Run Windows
# Program" (nokaze-run-exe) uses it, and so do Heroic and Lutris. Fedora does
# not package it, so this takes the project's own release: one self-contained
# Python program. Newest release first; the first one with that download wins.
UMU_REPO="https://github.com/Open-Wine-Components/umu-launcher"
UMU_TAGS="$(curl -fsSL --retry 3 "${UMU_REPO}/releases.atom" | grep -oE 'releases/tag/[0-9][0-9A-Za-z.]*' | sed 's|.*/||' | awk '!seen[$0]++ && ++count <= 6')"
test -n "${UMU_TAGS}"
UMU_TAG="" UMU_FILE=""
for tag in ${UMU_TAGS}; do
    # no test builds
    [[ "${tag}" =~ ^[0-9]+(\.[0-9]+)*$ ]] || continue
    files="$(curl -fsSL --retry 3 "${UMU_REPO}/releases/expanded_assets/${tag}" |
        grep -oE "releases/download/${tag}/[^\"]+" | sed 's|.*/||' | sort -u || :)"
    echo "umu-launcher ${tag} files: ${files//$'\n'/ }"
    UMU_FILE="$(grep -m 1 -E 'zipapp\.tar$' <<<"${files}" || :)"
    if [[ -n "${UMU_FILE}" ]]; then
        UMU_TAG="${tag}"
        break
    fi
done
test -n "${UMU_TAG}"
curl -fL --retry 3 -o "/tmp/${UMU_FILE}" "${UMU_REPO}/releases/download/${UMU_TAG}/${UMU_FILE}"
mkdir -p /tmp/umu
tar -xf "/tmp/${UMU_FILE}" --no-same-owner -C /tmp/umu
install -m 0755 /tmp/umu/umu/umu-run /usr/bin/umu-run
rm -rf /tmp/umu "/tmp/${UMU_FILE}"
# It starts, and says which version it is
umu_version="$(umu-run --version 2>&1)"
echo "${umu_version}"
[[ "${umu_version}" == *"${UMU_TAG}"* ]]
mkdir -p /usr/share/reimei
echo "${UMU_TAG}" > /usr/share/reimei/umu-launcher-version

### D. Video ##################################################################
# Fedora leaves the patent-covered video formats (H.264, H.265, AAC ...) out of
# its own builds. These are the full builds from RPM Fusion, so videos in games,
# in the browser and in video players play, with the graphics card doing the
# decoding on AMD and Intel.

# If RPM Fusion is a step behind a Fedora update these can be uninstallable for
# a day or two. The build then goes on with Fedora's own builds and says so,
# so that a codec hiccup never holds back a security update.
codec_warning() { echo "::warning title=Video codecs::$1 could not be installed from RPM Fusion today; this build keeps Fedora's own."; }
if rpm -q ffmpeg-free >/dev/null 2>&1; then
    dnf5 swap -y --allowerasing ffmpeg-free ffmpeg || codec_warning "The full ffmpeg"
else
    dnf5 install -y --allowerasing ffmpeg || codec_warning "The full ffmpeg"
fi
if rpm -q mesa-va-drivers >/dev/null 2>&1; then
    dnf5 swap -y mesa-va-drivers mesa-va-drivers-freeworld || codec_warning "The full video-decoding driver"
else
    dnf5 install -y mesa-va-drivers-freeworld || codec_warning "The full video-decoding driver"
fi
dnf5 install -y --skip-unavailable mesa-va-drivers-freeworld.i686 intel-media-driver libva-intel-driver \
    gstreamer1-plugin-libav gstreamer1-plugins-bad-freeworld gstreamer1-plugins-ugly ||
    codec_warning "Some extra video parts"
echo "Video packages in this image:"
rpm -qa | grep -E '^(ffmpeg|libavcodec|mesa-va-drivers|intel-media-driver|libva-intel|gstreamer1-plugin)' | sort || :

### E. Apps: Flathub ##########################################################
# Apps come from Flathub. Fedora's image would add Fedora's own smaller app
# source at first start and offer a cut-down Flathub; Reimei sets up the whole
# of Flathub instead, from the first start.

curl -fsSL --retry 3 -o /tmp/flathub.flatpakrepo https://dl.flathub.org/repo/flathub.flatpakrepo
grep -q '^Url=https://dl.flathub.org/repo/' /tmp/flathub.flatpakrepo
grep -q '^GPGKey=' /tmp/flathub.flatpakrepo
install -Dm 0644 /tmp/flathub.flatpakrepo /etc/flatpak/remotes.d/flathub.flatpakrepo
rm -f /tmp/flathub.flatpakrepo
systemctl disable flatpak-add-fedora-repos.service fedora-third-party-refresh.service || :
drop_packages fedora-flathub-remote

### F. Not Fedora's desktop ###################################################
# Fedora asks that a system built from it does not carry Fedora's logos. The
# neutral set takes their place; Reimei's own logo and boot screen are put in
# by build.sh.
if rpm -q fedora-logos >/dev/null 2>&1; then
    dnf5 swap -y fedora-logos generic-logos
fi

# Fedora's Firefox package and its bookmarks: Reimei carries Mozilla's own
# Firefox (build.sh), so this one would only be a second copy.
drop_packages firefox firefox-langpacks fedora-bookmarks

# Updates: Reimei's own updater (reimei-update) downloads the system and the
# apps in the background. Without this part the app store would offer system
# updates of its own as well, including a move to the next Fedora.
drop_packages plasma-discover-rpm-ostree

# Fedora's look for the desktop (its wallpaper and logo) is not offered; the
# standard dark look is the base under Reimei's colours.
rm -rf /usr/share/plasma/look-and-feel/org.fedoraproject.*
for config_dir in /etc/xdg /usr/share/kde-settings/kde-profile/default/xdg; do
    [[ -d "${config_dir}" ]] || continue
    kwriteconfig6 --file "${config_dir}/kdeglobals" --group KDE --key LookAndFeelPackage org.kde.breezedark.desktop
done
test -d /usr/share/plasma/look-and-feel/org.kde.breezedark.desktop
# Panels and menus stay dark whatever colours a user picks, as before
kwriteconfig6 --file /etc/xdg/plasmarc --group Theme --key name breeze-dark
