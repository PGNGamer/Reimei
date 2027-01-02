#!/bin/bash
# Temporary probe of the base image (see .github/workflows/probe.yml).
# Usage: probe.sh facts | nvidia | nvidia-580xx
set -u
section() { echo; echo "##### $* #####"; }
MODE="${1:-facts}"
KVER="$(ls /usr/lib/modules | head -n 1)"
FEDORA="$(rpm -E %fedora)"

rpmfusion() {
    section rpmfusion-keys
    dnf5 install -y distribution-gpg-keys 2>&1 | tail -n 4
    ls /usr/share/distribution-gpg-keys/rpmfusion/ | grep -E "fedora-(${FEDORA}|latest|rawhide)" || ls /usr/share/distribution-gpg-keys/rpmfusion/ | tail -n 20
    mkdir -p /tmp/rf && cd /tmp/rf || exit 1
    for flavor in free nonfree; do
        curl -fsSL -o "rpmfusion-${flavor}-release.rpm" "https://mirrors.rpmfusion.org/${flavor}/fedora/rpmfusion-${flavor}-release-${FEDORA}.noarch.rpm"
        rpmkeys --import "/usr/share/distribution-gpg-keys/rpmfusion/RPM-GPG-KEY-rpmfusion-${flavor}-fedora-${FEDORA}"; echo "import ${flavor}: $?"
        rpmkeys --checksig --verbose "rpmfusion-${flavor}-release.rpm"; echo "checksig ${flavor}: $?"
    done
    dnf5 install -y ./rpmfusion-free-release.rpm ./rpmfusion-nonfree-release.rpm 2>&1 | tail -n 6
    cd / || exit 1
    rpm -ql rpmfusion-free-release rpmfusion-nonfree-release
}

if [[ "${MODE}" == facts ]]; then
    section repo-files
    ls -la /usr/share/dnf5 /usr/share/dnf5/repos.d /etc/dnf /etc/dnf/repos.override.d /usr/share/dnf5/repos.override.d 2>&1
    rpm -ql fedora-repos fedora-repos-archive fedora-workstation-repositories | head -n 40
    cat /etc/dnf/dnf.conf 2>&1
    rpmfusion

    section umu-release-files
    R=https://github.com/Open-Wine-Components/umu-launcher
    tags="$(curl -fsSL "${R}/releases.atom" | grep -oE 'releases/tag/[^"<]+' | sed 's|.*/||' | awk '!s[$0]++' | head -n 4)"
    echo "tags: ${tags//$'\n'/ }"
    for t in ${tags}; do
        echo "== ${t}"
        curl -fsSL "${R}/releases/expanded_assets/${t}" | grep -oE "releases/download/${t}/[^\"]+" | sed 's|.*/||' | sort -u
    done
    t="$(head -n 1 <<<"${tags}")"
    zip="$(curl -fsSL "${R}/releases/expanded_assets/${t}" | grep -oE "releases/download/${t}/[^\"]+" | sed 's|.*/||' | sort -u | grep -i zipapp | head -n 1)"
    if [[ -n "${zip}" ]]; then
        curl -fsSL -o "/tmp/${zip}" "${R}/releases/download/${t}/${zip}" && tar -tvf "/tmp/${zip}" | head -n 20
        mkdir -p /tmp/umu && tar -xf "/tmp/${zip}" -C /tmp/umu && find /tmp/umu -maxdepth 2 | head; file /tmp/umu/*/umu-run 2>/dev/null; head -c 200 /tmp/umu/*/umu-run | head -n 2
        /tmp/umu/*/umu-run --version 2>&1 | head -n 3
    fi
    rpm -qa | grep -E '^python3-(xlib|filelock|urllib3|pyzstd|cbor2|xxhash)' || echo "python deps: none of those installed"
    python3 --version

    section gaming-dry-runs
    for set in "steam steam-devices" "gamescope" "mangohud mangohud.i686 vkBasalt vkBasalt.i686" "lutris" "winetricks" "protontricks" "goverlay" "cage icoutils webkitgtk6.0"; do
        echo "--- ${set}"
        # shellcheck disable=SC2086
        dnf5 install --assumeno ${set} 2>&1 | grep -E '^ [A-Za-z0-9]|Installing:|Upgrading:|Removing|Transaction Summary|Total size|After this|packages$|Problem|conflict|No match|Failed' | awk '{print $1, $2, $3, $4, $5}' | paste -sd ';' | fold -w 300
    done

    section steam-real
    dnf5 install -y steam steam-devices 2>&1 | tail -n 12
    rpm -ql steam | head -n 40
    rpm -q --scripts steam | head -n 40
    ls -la /usr/share/applications/ | grep -i steam
    ls /usr/lib/udev/rules.d | grep -i -E 'steam|valve'
    rpm -ql steam-devices
    ls /usr/lib/sysctl.d /usr/lib/firewalld/services 2>/dev/null | grep -i steam
    rpm -qa | grep -c i686

    section logos
    dnf5 swap -y fedora-logos generic-logos 2>&1 | tail -n 6
    rpm -ql generic-logos | head -n 60
    ls /usr/share/plymouth/themes/spinner /usr/share/plymouth/themes/bgrt 2>&1
    ls /usr/share/icons/hicolor/48x48/apps | grep -i -E 'fedora|start|logo' | head
    grep -rl -i fedora /usr/share/plasma/look-and-feel/*/metadata.json /usr/share/plasma/look-and-feel/*/contents/defaults 2>/dev/null | head
    cat /usr/share/plasma/look-and-feel/org.fedoraproject.fedora.desktop/contents/defaults 2>&1 | head -n 40
    cat /etc/xdg/kcm-about-distrorc /etc/xdg/plasmasetuprc /etc/plasmalogin.conf 2>&1 | head -n 80
    cat /usr/share/plasma/layout-templates/org.kde.plasma.desktop.defaultPanel/contents/layout.js | head -n 60
    rpm -qf /usr/share/plasma/layout-templates/org.kde.plasma.desktop.defaultPanel/contents/layout.js /usr/lib/plasmalogin/defaults.conf /etc/xdg/kcm-about-distrorc

    section discover
    rpm -qa | grep -i -E 'discover|packagekit|appstream' | sort
    cat /etc/xdg/PlasmaDiscoverUpdates 2>&1
    cat /etc/xdg/autostart/org.kde.discover.notifier.desktop | grep -v '\[' | head -n 12
    systemctl cat rpm-ostreed-automatic.service rpm-ostreed-automatic.timer bootc-fetch-apply-updates.service bootc-fetch-apply-updates.timer 2>&1 | grep -v '^#' | grep -v '^$'
    systemctl cat flatpak-add-fedora-repos.service fedora-third-party-refresh.service fedora-kinoite-plasmalogin-workaround.service 2>&1 | grep -v '^#' | grep -v '^$'
    cat /usr/lib/fedora-third-party/conf.d/*.conf; cat /usr/share/flatpak/fedora-flathub.filter
    ls -la /usr/share/flatpak/preinstall.d /etc/flatpak/preinstall.d /etc/flatpak/installations.d

    section kernel-install
    ls -la /usr/lib/kernel/install.d /etc/kernel 2>&1
    cat /usr/lib/kernel/install.conf 2>&1

    section dracut-trial
    time (DRACUT_NO_XATTR=1 dracut --no-hostonly --kver "${KVER}" --reproducible --tmpdir /tmp --add fido2 -f /tmp/initramfs-test.img 2>&1 | tail -n 15; echo "dracut rc: ${PIPESTATUS[0]}")
    ls -la /tmp/initramfs-test.img "/usr/lib/modules/${KVER}/initramfs.img"
    lsinitrd /tmp/initramfs-test.img 2>/dev/null | grep -E 'dracut modules:' -A 80 | head -n 90

    section misc
    ls /usr/lib/modules/"${KVER}"/kernel/drivers/misc/ 2>/dev/null | grep -i ntsync; modinfo -k "${KVER}" ntsync 2>&1 | head -n 3
    grep -E 'CONFIG_(NTSYNC|SCHED_CLASS_EXT|PREEMPT_DYNAMIC|PREEMPT_LAZY|HZ_1000|HZ=|MODULE_SIG_FORCE|MODULE_SIG=|LOCK_DOWN|SECURITY_LOCKDOWN|DRM_NOUVEAU|DRM_NOVA|NOVA_CORE|JOYSTICK_XPAD|HID_NINTENDO|HID_PLAYSTATION|HID_STEAM)' "/usr/lib/modules/${KVER}/config"
    getent group | grep -E 'wheel|gamemode|input|video|render|kvm'
    cat /usr/lib/systemd/system.conf.d/*.conf /usr/lib/systemd/user.conf.d/*.conf 2>/dev/null | grep -v '^#' | head
    grep -r NOFILE /usr/lib/systemd/system.conf /etc/systemd/system.conf 2>/dev/null | head -n 4
    cat /etc/skel/.bashrc | head -n 30; ls /etc/profile.d
    ls -la /usr/share/containers /etc/containers/registries.d 2>&1 | head -n 30
    cat /usr/share/containers/policy.json /etc/containers/policy.json 2>&1 | head -n 30
    ls -la / /opt /usr/local 2>&1 | head -n 60
    rpm -q toolbox fedora-toolbox plasma-welcome kde-connect akmods sshd openssh-server spice-vdagent 2>&1
    section done
    exit 0
fi

### NVIDIA trial: build the kernel module the way the image build will ##########
rpmfusion >/dev/null 2>&1
case "${MODE}" in
    nvidia) AKMOD=akmod-nvidia; DRV=xorg-x11-drv-nvidia; KMOD=nvidia ;;
    nvidia-580xx) AKMOD=akmod-nvidia-580xx; DRV=xorg-x11-drv-nvidia-580xx; KMOD=nvidia-580xx ;;
    *) echo "unknown mode ${MODE}"; exit 2 ;;
esac

section "install ${AKMOD}"
time dnf5 install -y "${AKMOD}" "${DRV}" "${DRV}-cuda" "${DRV}-libs.i686" "${DRV}-cuda-libs.i686" "${DRV}-power" libva-nvidia-driver \
    "kernel-devel-${KVER}" "kernel-devel-matched-${KVER}" 2>&1 | tail -n 25
rpm -qa | grep -i -E 'nvidia|akmod|kmodtool|kernel-devel' | sort
section "package contents"
rpm -ql "${AKMOD}"
rpm -q --scripts "${AKMOD}" | head -n 40
rpm -ql "${DRV}" | grep -v -E '\.so|/doc/|/licenses/|\.icd|man/' | head -n 80
rpm -q --scripts "${DRV}" | head -n 80
rpm -ql "${DRV}-power" 2>/dev/null; rpm -q --scripts "${DRV}-power" 2>/dev/null | head -n 30
cat /usr/lib/modprobe.d/*nvidia* /etc/modprobe.d/*nvidia* 2>/dev/null
cat /usr/lib/dracut/dracut.conf.d/*nvidia* /etc/dracut.conf.d/*nvidia* 2>/dev/null
ls /etc/rpm /usr/lib/rpm/macros.d | grep -i -E 'nvidia|kmod|akmod'; cat /etc/rpm/macros.nvidia-kmod 2>/dev/null
ls /usr/src/akmods/ 2>&1
rpm -qp --qf '%{NAME} %{VERSION}\n' /usr/src/akmods/*.src.rpm 2>/dev/null
mkdir -p /tmp/srpm && (cd /tmp/srpm && rpm2cpio /usr/src/akmods/*.src.rpm 2>/dev/null | cpio -idm 2>/dev/null; ls; grep -n -i -E 'open|_with|bcond|kmodsrc|proprietary' ./*.spec | head -n 40)
cat /usr/sbin/akmods | grep -n -E 'root|whoami|id -u|runuser|akmods ' | head -n 30
ls -la /var/cache/akmods /var/log/akmods /run/akmods 2>&1; id akmods

section "build (proprietary or default flavour)"
time akmods --force --kernels "${KVER}" --kmod "${KMOD}"; echo "akmods rc: $?"
ls -la "/usr/lib/modules/${KVER}/extra/" "/usr/lib/modules/${KVER}/extra/"* 2>&1 | head -n 30
for ko in /usr/lib/modules/"${KVER}"/extra/*/nvidia.ko*; do modinfo "${ko}" | grep -E '^(filename|version|license|vermagic|signer|sig_)' ; done
rpm -qa | grep -i kmod-nvidia
ls -la /var/cache/akmods/ /var/cache/akmods/* 2>&1 | head -n 30
for log in /var/cache/akmods/*/*.failed.log; do [[ -f "${log}" ]] && { echo "--- ${log}"; tail -n 60 "${log}"; }; done
tail -n 30 /var/log/akmods/akmods.log 2>/dev/null

section "remove the build tools"
dnf5 remove -y --no-autoremove "${AKMOD}" "kernel-devel-${KVER}" "kernel-devel-matched-${KVER}" 2>&1 | tail -n 15
rpm -qa | grep -i -E 'nvidia|akmod|kernel-devel' | sort
rpm -V "${DRV}" | head; echo "verify rc $?"
dnf5 check 2>&1 | tail -n 5
ls /usr/lib/modules/"${KVER}"/extra/*/ 2>&1 | head

if [[ "${MODE}" == nvidia ]]; then
    section "open flavour"
    dnf5 install -y "${AKMOD}" "kernel-devel-${KVER}" "kernel-devel-matched-${KVER}" 2>&1 | tail -n 3
    rpm -e --nodeps "$(rpm -qa | grep '^kmod-nvidia-[0-9]')" 2>&1
    rm -rf "/usr/lib/modules/${KVER}/extra/nvidia" /var/cache/akmods/nvidia
    echo '%_with_kmod_nvidia_open 1' > /etc/rpm/macros.nvidia-kmod
    time akmods --force --kernels "${KVER}" --kmod "${KMOD}"; echo "akmods rc: $?"
    for ko in /usr/lib/modules/"${KVER}"/extra/*/nvidia.ko*; do modinfo "${ko}" | grep -E '^(filename|version|license|vermagic)'; done
    for log in /var/cache/akmods/*/*.failed.log; do [[ -f "${log}" ]] && { echo "--- ${log}"; tail -n 60 "${log}"; }; done
fi
section done
