#!/bin/bash
# Temporary probe of the base image (see .github/workflows/probe.yml).
set -u
section() { echo; echo "##### $* #####"; }

section os-release
cat /usr/lib/os-release
ls -l /etc/os-release

section tools
for tool in dnf5 dnf bootc rpm-ostree flatpak jq kwriteconfig6 fc-match gio curl python3 plymouth-set-default-theme dracut akmods ostree skopeo podman toolbox distrobox firefox steam gamescope mangohud umu-run cage sshd mokutil efibootmgr notify-send kdialog wrestool pkexec; do
    printf '%-28s %s\n' "${tool}" "$(command -v "${tool}" || echo MISSING)"
done
bootc --version; rpm-ostree --version | head -n 3; dnf5 --version | head -n 2

section kernel
ls /usr/lib/modules
rpm -qa 'kernel*' | sort
for d in /usr/lib/modules/*/; do ls -la "${d}" | head -n 20; done

section packages
rpm -qa --qf '%{NAME} %{VERSION}-%{RELEASE}.%{ARCH}\n' | sort

section repos
ls -la /etc/yum.repos.d
grep -H -E '^\[|^enabled' /etc/yum.repos.d/*.repo

section units-enabled
systemctl list-unit-files --state=enabled --no-pager 2>&1 | head -n 200
section units-timers
systemctl list-unit-files --type=timer --no-pager 2>&1 | head -n 80
section presets
ls /usr/lib/systemd/system-preset /usr/lib/systemd/user-preset 2>&1
grep -H -v '^#' /usr/lib/systemd/system-preset/*.preset 2>/dev/null | grep -i -E 'bootc|rpm-ostree|plasma|sddm|sshd|flatpak|akmods|zram|fwupd' | head -n 60

section display-manager
ls -la /etc/systemd/system/display-manager.service /usr/lib/systemd/system/display-manager.service 2>&1
ls /usr/lib/systemd/system | grep -i -E 'sddm|plasmalogin|plasma-setup|plasma-login|gdm|greetd' || true
ls -la /usr/lib/plasmalogin 2>&1 | head; ls -la /etc/plasmalogin* /etc/sddm* 2>&1 | head -n 20
for f in /usr/lib/plasmalogin/defaults.conf /usr/lib/sddm/sddm.conf.d/*.conf /etc/sddm.conf; do [[ -f "${f}" ]] && { echo "--- ${f}"; cat "${f}"; }; done
systemctl cat plasma-setup.service 2>&1 | head -n 40
rpm -ql plasma-setup 2>&1 | grep -v -E '/locale/|\.mo$' | head -n 40

section desktop-files
ls /usr/share/applications
section autostart
ls -la /etc/xdg/autostart /etc/skel /etc/skel/.config 2>&1
section sessions
ls /usr/share/wayland-sessions /usr/share/xsessions 2>&1
section wallpapers
ls /usr/share/wallpapers 2>&1
section plasma-layout
ls /usr/share/plasma/layout-templates 2>&1
ls /usr/share/plasma/look-and-feel 2>&1
ls -la /usr/share/kde-settings/kde-profile/default/xdg 2>&1
cat /usr/share/kde-settings/kde-profile/default/xdg/kdeglobals 2>&1 | head -n 40
ls /etc/xdg | head -n 80
section plymouth
ls /usr/share/plymouth/themes; plymouth-set-default-theme 2>&1
section flatpak
ls -la /etc/flatpak /etc/flatpak/remotes.d /usr/share/flatpak /usr/share/flatpak/remotes.d /usr/lib/fedora-third-party /usr/lib/fedora-third-party/conf.d 2>&1
cat /etc/flatpak/remotes.d/* /usr/share/flatpak/remotes.d/* 2>/dev/null | head -n 60
section bootc
ls -la /usr/lib/bootc /usr/lib/bootc/install /usr/lib/bootc/kargs.d 2>&1
cat /usr/lib/bootc/install/*.toml /usr/lib/bootc/kargs.d/*.toml 2>/dev/null
cat /usr/lib/ostree/prepare-root.conf 2>&1
cat /etc/rpm-ostreed.conf 2>&1
ls /usr/lib/dracut/dracut.conf.d /etc/dracut.conf.d 2>&1
cat /usr/lib/dracut/dracut.conf.d/*.conf 2>/dev/null | head -n 60
section fonts
fc-match system-ui; fc-match sans-serif; fc-match monospace
for lang in ja ko zh-cn zh-tw ru el ar he th hi; do printf '%s: %s\n' "${lang}" "$(fc-list ":lang=${lang}" family | sort -u | head -n 2 | paste -sd ';')"; done
section sysctl
cat /usr/lib/sysctl.d/*.conf 2>/dev/null | grep -v '^#' | grep -v '^$' | head -n 60
ls /usr/lib/modules-load.d /etc/modules-load.d 2>&1
ls /usr/lib/udev/rules.d | grep -i -E 'steam|game|input|joy|xbox|sony|nintendo|60-io|zram' || true
cat /usr/lib/systemd/zram-generator.conf 2>&1
section selinux-policy
ls /etc/containers; cat /etc/containers/policy.json 2>&1 | head -n 40
section passwd
cat /usr/lib/passwd 2>/dev/null | head -n 80; echo ---; cat /etc/passwd
section pam
ls /etc/pam.d | head -n 80
section mime
cat /etc/xdg/mimeapps.list /usr/share/applications/mimeapps.list 2>&1 | head -n 60
section logos
rpm -q fedora-logos generic-logos fedora-release-kinoite fedora-release-common fedora-release-identity-kinoite kde-settings plasma-lookandfeel-fedora f45-backgrounds-kde 2>&1
rpm -q --whatrequires fedora-logos 2>&1 | head -n 20
rpm -q --whatrequires system-logos 2>&1 | head -n 20

section rpmfusion
dnf5 install -y "https://mirrors.rpmfusion.org/free/fedora/rpmfusion-free-release-45.noarch.rpm" "https://mirrors.rpmfusion.org/nonfree/fedora/rpmfusion-nonfree-release-45.noarch.rpm" 2>&1 | tail -n 15
ls /etc/yum.repos.d
grep -H -E '^\[|^enabled' /etc/yum.repos.d/rpmfusion*.repo
dnf5 repolist --all 2>&1 | head -n 60

section available
for pkg in steam steam-devices gamescope gamescope-session mangohud vkBasalt gamemode lutris umu-launcher winetricks protontricks goverlay \
    akmod-nvidia akmods xorg-x11-drv-nvidia xorg-x11-drv-nvidia-libs xorg-x11-drv-nvidia-cuda xorg-x11-drv-nvidia-cuda-libs xorg-x11-drv-nvidia-power xorg-x11-drv-nvidia-kmodsrc nvidia-settings nvidia-modprobe nvidia-kmod-common \
    akmod-nvidia-580xx xorg-x11-drv-nvidia-580xx xorg-x11-drv-nvidia-580xx-libs xorg-x11-drv-nvidia-580xx-cuda xorg-x11-drv-nvidia-580xx-cuda-libs xorg-x11-drv-nvidia-580xx-power nvidia-580xx-kmod-common nvidia-settings-580xx \
    akmod-nvidia-470xx kmod-nvidia kmod-nvidia-open akmod-nvidia-open libva-nvidia-driver nvidia-vaapi-driver \
    mesa-va-drivers-freeworld mesa-vdpau-drivers-freeworld mesa-va-drivers mesa-vulkan-drivers mesa-dri-drivers ffmpeg ffmpeg-free libavcodec-freeworld intel-media-driver libva-intel-driver \
    gstreamer1-plugins-bad-freeworld gstreamer1-plugins-ugly gstreamer1-plugin-libav openh264 mozilla-openh264 \
    cage webkitgtk6.0 python3-gobject icoutils plasma-setup plasma-login-manager sddm jq kernel-devel kernel-devel-matched \
    generic-logos generic-release generic-release-common scx-scheds scx-tools xone xpadneo xone-kmod akmod-xone akmod-xpadneo input-remapper antimicrox \
    bazaar plasma-discover plasma-discover-rpm-ostree plasma-discover-flatpak flatpak-kcm fwupd zram-generator-defaults \
    vulkan-tools mesa-demos glx-utils joystick-support evtest libXNVCtrl qemu-guest-agent openssh-server mokutil sbsigntools; do
    found="$(dnf5 repoquery --quiet --latest-limit=1 --qf '%{name}-%{version}-%{release}.%{arch} [%{repoid}]\n' "${pkg}" 2>/dev/null | sort -u | paste -sd ' ')"
    printf '%-40s %s\n' "${pkg}" "${found:-NOT AVAILABLE}"
done

section kernel-devel-match
kver="$(ls /usr/lib/modules | head -n 1)"
echo "image kernel: ${kver}"
dnf5 repoquery --quiet --qf '%{name}-%{version}-%{release}.%{arch} [%{repoid}]\n' kernel-core kernel-devel kernel-devel-matched 2>&1 | sort -u

section steam-dry-run
dnf5 install --assumeno steam steam-devices gamescope mangohud mangohud.i686 vkBasalt vkBasalt.i686 gamemode umu-launcher lutris 2>&1 | tail -n 400

section nvidia-dry-run
dnf5 install --assumeno akmod-nvidia xorg-x11-drv-nvidia xorg-x11-drv-nvidia-cuda xorg-x11-drv-nvidia-libs.i686 xorg-x11-drv-nvidia-power libva-nvidia-driver 2>&1 | tail -n 120
section nvidia-580-dry-run
dnf5 install --assumeno akmod-nvidia-580xx xorg-x11-drv-nvidia-580xx xorg-x11-drv-nvidia-580xx-cuda xorg-x11-drv-nvidia-580xx-libs.i686 xorg-x11-drv-nvidia-580xx-power 2>&1 | tail -n 120
section codecs-dry-run
dnf5 swap --assumeno ffmpeg-free ffmpeg --allowerasing 2>&1 | tail -n 80
dnf5 install --assumeno mesa-va-drivers-freeworld mesa-va-drivers-freeworld.i686 intel-media-driver libavcodec-freeworld 2>&1 | tail -n 60
section logos-dry-run
dnf5 swap --assumeno fedora-logos generic-logos 2>&1 | tail -n 40
section firefox
rpm -q firefox firefox-langpacks fedora-bookmarks 2>&1
rpm -ql firefox 2>/dev/null | grep -E 'applications|/usr/bin' | head
dnf5 remove --assumeno firefox firefox-langpacks 2>&1 | tail -n 30
section done
