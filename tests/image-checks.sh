#!/bin/bash
# Checks a running Reimei system from the inside. tests/image-test.sh copies
# this into the virtual PC and runs it there as root.
#
#   image-checks.sh system [GRAPHICS]   the system itself (any time after start)
#   image-checks.sh desktop USER        the signed-in desktop of USER
#   image-checks.sh moved USER          a PC that was updated from the earlier base:
#                                       the account, files and apps are still there
#   image-checks.sh updater             after the updater has run: nothing was refused to it
#   image-checks.sh windows USER EXE    USER starts the Windows program EXE the way a
#                                       double-click does; it has to run and do its work
#                                       (exit 3: Steam's servers could not be reached)
#
# Prints one line per check and exits 1 if any line says FAIL.

set -u

failed=0
ok() { echo "  ok    $*"; }
bad() { echo "  FAIL  $*"; failed=1; }
note() { echo "  note  $*"; }
# check "what it means" command...   passes when the command succeeds
check() {
    local label="$1"
    shift
    if "$@" >/dev/null 2>&1; then ok "${label}"; else bad "${label}"; fi
}
is() {
    local label="$1" got="$2" want="$3"
    if [[ "${got}" == "${want}" ]]; then ok "${label}: ${got}"; else bad "${label}: '${got}', expected '${want}'"; fi
}

system_checks() {
    local graphics="${1:-}" name line unit

    echo "The system says what it is"
    # shellcheck disable=SC1091
    . /usr/lib/os-release
    is "name" "${NAME:-}" "Reimei"
    is "id" "${ID:-}" "reimei"
    is "related to" "${ID_LIKE:-}" "fedora"
    is "made by" "${VENDOR_NAME:-}" "Kuraboshi"
    note "version ${VERSION:-?}, kernel $(uname -r)"
    note "image: $(bootc status --format=json 2>/dev/null | jq -r '.status.booted.image | "\(.image.image) version \(.version // "?")"' 2>/dev/null)"

    echo "Nothing from Bazzite or Universal Blue"
    line="$(rpm -qa | grep -i -E 'bazzite|ublue' | paste -sd ' ')"
    is "packages named after them" "${line}" ""
    check "no /usr/share/ublue-os" test ! -e /usr/share/ublue-os
    # reimei-migrate clears this on a PC that had the earlier base; give it a moment
    for _ in $(seq 1 30); do
        [[ -e /var/lib/reimei/migrated-to-own-base ]] && break
        sleep 2
    done
    check "the one-time tidy-up has run" test -e /var/lib/reimei/migrated-to-own-base
    check "no /etc/bazzite" test ! -e /etc/bazzite
    line="$(grep -rIl -i -E 'bazzite|ublue' /etc 2>/dev/null | head -n 20 | paste -sd ' ')"
    if [[ -n "${line}" ]]; then bad "files in /etc that still name them: ${line}"; else ok "no file in /etc names them"; fi
    line="$(find /etc/systemd -xtype l 2>/dev/null | head -n 20 | paste -sd ' ')"
    if [[ -n "${line}" ]]; then note "links in /etc/systemd that point at nothing: ${line}"; else ok "no dangling service links"; fi

    echo "Gaming parts"
    for name in steam gamescope mangohud gamemoderun umu-run; do
        check "${name} is installed" command -v "${name}"
    done
    note "Steam package: $(rpm -q --qf '%{NAME}-%{VERSION} from %{VENDOR}' steam 2>&1)"
    check "umu-launcher starts" umu-run --version
    check "GE-Proton is built in" bash -c 'ls /usr/share/steam/compatibilitytools.d/GE-Proton*/proton'
    check "ntsync is available to games" test -e /dev/ntsync
    check "32-bit graphics libraries for older games" bash -c 'ls /usr/lib/libGL.so.1 /usr/lib/libvulkan.so.1'
    note "video: $(rpm -q ffmpeg mesa-va-drivers-freeworld 2>&1 | paste -sd ' ')"
    if [[ -n "${graphics}" ]]; then
        is "graphics driver of this image" "$(cat /usr/share/reimei/graphics 2>/dev/null)" "${graphics}"
    fi

    echo "Reimei's own parts"
    for name in firefox reimei-task-manager reimei-files reimei-run-exe reimei-setup cage flatpak; do
        check "${name} is installed" command -v "${name}"
    done
    check "Task Manager can read this PC" reimei-task-manager --sample
    is "system font" "$(fc-match -f '%{family[0]}' system-ui 2>/dev/null)" "Reimei Sans"
    check "Kuraboshi logo is in the system" test -s /usr/share/reimei/kuraboshi/kuraboshi-logo-on-dark.svg
    line="$(flatpak remotes --system --columns=name 2>/dev/null | paste -sd ' ')"
    if [[ " ${line} " == *" flathub "* ]]; then ok "apps come from Flathub"; else bad "Flathub is not set up (sources: ${line:-none})"; fi

    echo "Updates and services"
    is "updater timer" "$(systemctl is-active reimei-update.timer 2>&1)" "active"
    # switched off by the test on the NVIDIA images (see NO_CARD in image-test.sh)
    if [[ "${graphics:-amd-intel}" == amd-intel ]]; then
        is "graphics-card check timer" "$(systemctl is-active reimei-graphics-match.timer 2>&1)" "active"
    fi
    check "this PC may start new versions (Secure Boot)" /usr/libexec/reimei-secure-boot-check
    note "kernel signed by: $(cat /usr/share/reimei/kernel-signer 2>&1)"
    # "off": this virtual PC has no Secure Boot, and the certificate is there
    is "Secure Boot key set-up" "$(/usr/libexec/reimei-secure-boot-key status 2>&1)" "off"
    line=" $(cat /proc/cmdline) "
    if [[ "${line}" == *" rhgb "* && "${line}" == *" quiet "* ]]; then ok "the boot options ask for Reimei's boot screen"; else bad "the boot options do not ask for the boot screen"; fi
    check "KDE's welcome window is not in the system" bash -c '! command -v plasma-welcome'
    note "system state: $(systemctl is-system-running 2>&1)"
    while IFS= read -r unit; do
        [[ -n "${unit}" ]] || continue
        case "${unit}" in
            # stopped by the test itself when it creates the account
            reimei-first-start.service | plasma-setup.service) note "${unit} failed (the test stops it)" ;;
            # KDE's crash reporter, when nobody is signed in to show a crash to.
            # What crashed is listed below.
            # NVIDIA's own services, in a virtual PC without an NVIDIA card
            nvidia-*.service) note "${unit} failed (there is no NVIDIA card here)" ;;
            drkonqi-coredump-processor@*.service) note "a crash could not be reported to a signed-in user" ;;
            *) bad "service failed: ${unit}"; systemctl status --no-pager --lines=12 "${unit}" 2>&1 | sed 's/^/          /' ;;
        esac
    done < <(systemctl list-units --failed --plain --no-legend 2>/dev/null | awk '{ print $1 }')
    line="$(coredumpctl list --no-pager --no-legend 2>/dev/null | awk '{ print $(NF-1) " (" $(NF-3) ")" }' | sort | uniq -c | paste -sd ';')"
    note "programs that crashed since start: ${line:-none}"
    if [[ "${line}" =~ (kwin_wayland|plasmashell|reimei-) ]]; then bad "part of the desktop crashed"; fi
    line="$(journalctl -b --no-pager 2>/dev/null | grep -c 'avc:  denied' || :)"
    note "SELinux refusals since start: ${line}"
    journalctl -b --no-pager 2>/dev/null | grep 'avc:  denied' | sed -E 's/.*avc:  denied +//; s/ pid=[0-9]+//; s/ ino=[0-9]+//' | sort | uniq -c | sort -rn | head -n 12 | sed 's/^/          /'
    note "boot options: $(cat /proc/cmdline)"
    note "start-up time: $(systemd-analyze 2>/dev/null | head -n 1)"
    systemd-analyze blame --no-pager 2>/dev/null | head -n 8 | sed 's/^/          /'
    note "power profile: $(tuned-adm active 2>&1 | paste -sd ' ')"
}

# Reimei's own parts of the desktop: that each one is chosen, and that it works
look_checks() {
    local user="$1" uid="$2" home config line part
    shift 2
    local run=("$@")
    home="$(getent passwd "${user}" | cut -d: -f6)"
    config=(env "XDG_CONFIG_DIRS=${home}/.config/kdedefaults:/etc/xdg" kreadconfig6)
    is "panel style" "$("${run[@]}" "${config[@]}" --file plasmarc --group Theme --key name 2>/dev/null)" "reimei"
    is "app icons" "$("${run[@]}" "${config[@]}" --file kdeglobals --group Icons --key Theme 2>/dev/null)" "reimei"
    line="$(pgrep -u "${user}" -x kwin_wayland | head -n 1)"
    if grep -q 'org\.reimei\.frame\.so' "/proc/${line}/maps" 2>/dev/null; then ok "windows have Reimei's frame"; else bad "the window manager did not load Reimei's window frame"; fi
    is "window keys as in Windows" "$("${run[@]}" busctl --user call org.kde.KWin /Scripting org.kde.kwin.Scripting isScriptLoaded s org.reimei.keys 2>/dev/null)" "b true"
    line="$(grep -E '^(ReimeiWindowUp|Window Quick Tile Top)=' "${home}/.config/kglobalshortcutsrc" 2>/dev/null | cut -d, -f1 | sort | paste -sd ' ')"
    is "Windows key and Up" "${line}" "ReimeiWindowUp=Meta+Up Window Quick Tile Top=none"
    line="$(cat "${home}/.config/plasma-org.kde.plasma.desktop-appletsrc" 2>/dev/null)"
    for part in plugin=org.reimei.start plugin=org.reimei.corner wallpaperplugin=org.reimei.daybreak; do
        if [[ "${line}" == *"${part}"* ]]; then ok "the desktop has ${part#*=}"; else bad "the desktop lacks ${part#*=}"; fi
    done
    note "wallpaper: $(grep -E '^(wallpaperplugin|Image)=' <<<"${line}" | sort -u | paste -sd ' ')"
    # The two pieces of the taskbar: one in the middle (132), one at the right (2),
    # each as long as what is in it (1) and see-through (2)
    line="$(awk -F= '/^\[/ { panel = $0 } $1 == "alignment" { a[panel] = $2 } $1 == "panelLengthMode" { l[panel] = $2 } $1 == "panelOpacity" { o[panel] = $2 }
        END { for (panel in a) print a[panel] "/" l[panel] "/" o[panel] }' "${home}/.config/plasmashellrc" 2>/dev/null | sort | paste -sd ' ')"
    is "taskbar in two pieces" "${line}" "132/1/2 2/1/2"
    # An account from before the update may have had others
    line="$(grep -A 1 -F '[Favorites-org.reimei.start.favorites-global]' "${home}/.config/kactivitymanagerd-statsrc" 2>/dev/null | sed -n 's/^ordering=//p')"
    if [[ "${line}" == reimei-files.desktop,* ]]; then ok "the Start menu has Reimei's apps pinned"
    elif [[ -e /var/lib/reimei-test-hostname ]]; then note "pinned in the Start menu: ${line:-nothing}"
    else bad "the Start menu has other apps pinned: ${line:-nothing}"; fi
    line="$(journalctl -b --no-pager -o cat "_UID=${uid}" 2>/dev/null | grep -E 'org\.reimei\.(start|corner|daybreak|keys|frame)' | sort -u | head -n 12)"
    if [[ -z "${line}" ]]; then ok "Reimei's parts of the desktop report no errors"; else bad "Reimei's parts of the desktop report:"; cut -c1-220 <<<"${line}" | sed 's/^/          /'; fi
}

desktop_checks() {
    local user="$1" uid run line
    uid="$(id -u "${user}")"
    run=(runuser -u "${user}" -- env "XDG_RUNTIME_DIR=/run/user/${uid}" "DBUS_SESSION_BUS_ADDRESS=unix:path=/run/user/${uid}/bus" "HOME=$(getent passwd "${user}" | cut -d: -f6)")

    echo "The desktop of ${user}"
    check "desktop shell is running" pgrep -u "${user}" -x plasmashell
    check "window manager is running" pgrep -u "${user}" -f kwin_wayland
    line="$(loginctl show-session "$(loginctl list-sessions --no-legend | awk -v u="${user}" '$3 == u { print $1; exit }')" -p Type --value 2>/dev/null)"
    note "session type: ${line:-unknown}"
    # Read them the way the desktop does: the theme's defaults, which Plasma
    # writes into the user's folder at sign-in, come before the system's
    is "theme" "$(cat "$(getent passwd "${user}" | cut -d: -f6)/.config/kdedefaults/package" 2>/dev/null)" "org.reimei.desktop"
    is "colours" "$("${run[@]}" env "XDG_CONFIG_DIRS=$(getent passwd "${user}" | cut -d: -f6)/.config/kdedefaults:/etc/xdg" \
        kreadconfig6 --file kdeglobals --group General --key ColorScheme 2>/dev/null)" "Reimei"
    look_checks "${user}" "${uid}" "${run[@]}"
    line="$("${run[@]}" gio mime inode/directory 2>/dev/null | head -n 1)"
    if [[ "${line}" == *reimei-files.desktop* ]]; then ok "folders open in Reimei Files"; else bad "folders open in: ${line}"; fi
    for kind in application/x-msdownload application/vnd.microsoft.portable-executable application/x-msi; do
        line="$("${run[@]}" gio mime "${kind}" 2>/dev/null | head -n 1)"
        if [[ "${line}" == *reimei-run-exe.desktop* ]]; then ok "${kind} opens with Run Windows Program"; else bad "${kind} opens with: ${line}"; fi
    done
    line="$("${run[@]}" xdg-settings get default-web-browser 2>/dev/null)"
    is "web browser" "${line}" "firefox.desktop"
    line="$("${run[@]}" firefox --version 2>/dev/null | head -n 1)"
    if [[ "${line}" == *Firefox* ]]; then ok "Firefox starts: ${line}"; else bad "Firefox did not answer: ${line}"; fi
    line="$("${run[@]}" vulkaninfo --summary 2>/dev/null | grep -m 1 -E 'deviceName' | sed 's/^ *//')"
    note "Vulkan in this virtual PC: ${line:-not available}"
    line="$(pgrep -u "${user}" -x plasmashell | head -n 1)"
    check "GameMode may speed up the PC for the signed-in user" pkcheck --action-id com.feralinteractive.GameMode.governor-helper --process "${line}"
}

moved_checks() {
    local user="$1" home line
    home="$(getent passwd "${user}" | cut -d: -f6)"

    echo "What the PC had before the update is still there"
    check "the account ${user}" id "${user}"
    is "a document in the home folder" "$(cat "${home}/Documents/kept.txt" 2>/dev/null)" "written before the update"
    is "Windows programs, moved to the folder's present name" "$(cat "${home}/Games/reimei-windows/drive_c/kept.txt" 2>/dev/null)" "a Windows program"
    is "the Lutris games, where the Flathub version looks" "$(cat "${home}/.var/app/net.lutris.Lutris/data/lutris/kept.txt" 2>/dev/null)" "the list of games"
    line="$(grep -m 1 '^Exec=' "${home}/.config/autostart/steam.desktop" 2>/dev/null)"
    if [[ -z "${line}" ]]; then note "Steam was not set to start at sign-in"
    elif [[ "${line}" == "Exec=/usr/bin/steam "* ]]; then ok "Steam still starts at sign-in: ${line}"
    else bad "Steam's start at sign-in points at something that is gone: ${line}"; fi
    line="$(findmnt --noheadings --output TARGET /dev/nvme0n1p1 2>/dev/null | head -n 1)"
    is "the second drive is where it was" "${line}" "$(cat /var/lib/reimei-test-drive 2>/dev/null)"
    is "the second drive under its other name" "$(cat /run/media/media-automount/Games/library.txt 2>/dev/null)" "a game library"
    line="$(grep '^launchers=' "${home}/.config/plasma-org.kde.plasma.desktop-appletsrc" 2>/dev/null | paste -sd ' ')"
    if [[ "${line}" == *applications:org.kde.kwrite.desktop* ]]; then ok "the app the user pinned to the taskbar"; else bad "the app the user pinned to the taskbar is gone (${line:-nothing pinned})"; fi
    is "the picture on the lock screen" "$(kreadconfig6 --file "${home}/.config/kscreenlockerrc" --group Greeter --key WallpaperPlugin 2>/dev/null)" "org.kde.image"
    is "the picture on the sign-in screen" "$(kreadconfig6 --file /etc/plasmalogin.conf --group Greeter --key WallpaperPluginId 2>/dev/null)" "org.kde.image"
    check "the account can still become administrator" bash -c "id -nG '${user}' | grep -qw wheel"
    line="$(flatpak list --system --app --columns=application 2>/dev/null | paste -sd ' ')"
    if [[ -e /var/lib/reimei-test-app ]]; then
        if [[ " ${line} " == *" $(cat /var/lib/reimei-test-app) "* ]]; then ok "the app installed before the update: $(cat /var/lib/reimei-test-app)"; else bad "the app installed before the update is gone (apps: ${line:-none})"; fi
    else
        note "no app was installed before the update (apps now: ${line:-none})"
    fi
    line="$(grub2-editenv /boot/grub2/grubenv list 2>/dev/null | grep -E '^(boot_counter|fallback|greenboot_)' | paste -sd ' ')"
    if [[ -z "${line}" ]]; then ok "the boot menu is not counting down to the earlier system"; else bad "the boot menu will go back to the earlier system: ${line}"; fi
    line="$(bootc status --format=json 2>/dev/null | jq -r '.status.rollback.image.version // empty' 2>/dev/null)"
    if [[ -n "${line}" ]]; then ok "the earlier system is kept as the way back (version ${line})"; else bad "no earlier system to go back to"; fi
    is "PC name" "$(hostname)" "$(cat /var/lib/reimei-test-hostname 2>/dev/null)"
    # Lutris was part of the Bazzite-based system and now comes from Flathub. On a PC
    # that started on Reimei's own base it is one of the first-start apps, which this
    # test leaves out.
    if [[ -e /var/lib/reimei-test-app && ! -e /var/lib/reimei-test-own-base ]]; then
        for _ in $(seq 1 90); do
            flatpak info --system net.lutris.Lutris >/dev/null 2>&1 && break
            sleep 10
        done
        if flatpak info --system net.lutris.Lutris >/dev/null 2>&1; then
            ok "Lutris is back, from Flathub"
        else
            bad "Lutris did not come back"
            journalctl -b --no-pager -u reimei-added-apps.service -u reimei-migrate.service | tail -n 30 | cut -c1-200 | sed 's/^/          /'
        fi
    fi
}

# bootc needs to write security labels; it says nothing when it may not, and the
# PC would be stuck on the first update that brings a new one
updater_checks() {
    local line
    line="$(journalctl -b --no-pager 2>/dev/null | grep 'avc:  denied' | grep -E 'mac_admin.*unconfined_service_t' | head -n 1)"
    if [[ -z "${line}" ]]; then ok "the updater may write every security label"; else bad "the updater was refused: ${line}"; fi
}

# EXE is tests' own small Windows program: it writes reimei-windows-test.txt
# into the folder it is started from.
windows_checks() {
    local user="$1" exe="$2" uid home folder shell_pid out rc started took
    local -a session=()
    uid="$(id -u "${user}")"
    home="$(getent passwd "${user}" | cut -d: -f6)"
    folder="${home}/Downloads/windows-test"

    echo "A Windows program"
    install -d -o "${user}" -g "${user}" "${home}/Downloads" "${folder}"
    install -o "${user}" -g "${user}" -m 0644 "${exe}" "${folder}/hello.exe"
    rm -f "${folder}/reimei-windows-test.txt"
    # The signed-in desktop's own display, as a double-click would have it
    shell_pid="$(pgrep -u "${user}" -x plasmashell | head -n 1)"
    if [[ -n "${shell_pid}" ]]; then
        mapfile -t session < <(tr '\0' '\n' < "/proc/${shell_pid}/environ" | grep -E '^(DISPLAY|WAYLAND_DISPLAY|XAUTHORITY|XDG_SESSION_TYPE|XDG_CURRENT_DESKTOP)=')
    fi
    started="$(date +%s)"
    # REIMEI_SKIP_RUNTIMES: without the one-time download of Microsoft's Visual C++
    # runtime and fonts, which this small program does not need
    out="$(cd "${folder}" && timeout 1800 runuser -u "${user}" -- env "HOME=${home}" "XDG_RUNTIME_DIR=/run/user/${uid}" \
        "DBUS_SESSION_BUS_ADDRESS=unix:path=/run/user/${uid}/bus" "${session[@]}" REIMEI_SKIP_RUNTIMES=1 \
        reimei-run-exe "${folder}/hello.exe" 2>&1)"
    rc=$?
    took=$(( $(date +%s) - started ))
    out="$(cat "${folder}/reimei-windows-test.txt" 2>/dev/null | tr -d '\r')"$'\n'"${out}"
    if [[ "${out}" == "written by a Windows program"* ]]; then
        ok "a Windows .exe started and did its work: ${out%%$'\n'*} (first start took ${took} s, with the one-time download of Steam's runtime)"
    else
        tail -n 60 <<<"${out}" | cut -c1-220 | sed 's/^/          /'
        # umu-launcher fetches Steam's runtime from here before anything runs
        if [[ -z "$(find "${home}/.local/share/umu" -maxdepth 2 -name 'pressure-vessel' 2>/dev/null)" ]] &&
            { [[ "${out}" == *"network error"* ]] || ! curl -fsS --max-time 20 -o /dev/null https://repo.steampowered.com/; }; then
            note "Steam's runtime could not be downloaded, so the Windows program did not run"
            exit 3
        fi
        bad "the Windows test program did not do its work (exit ${rc}, after ${took} s)"
    fi
    note "umu-launcher $(cat /usr/share/reimei/umu-launcher-version 2>/dev/null), $(ls /usr/share/steam/compatibilitytools.d 2>/dev/null | paste -sd ' ')"
}

mode="${1:-system}"
shift || :
case "${mode}" in
    system) system_checks "$@" ;;
    desktop) desktop_checks "$@" ;;
    moved) moved_checks "$@" ;;
    windows) windows_checks "$@" ;;
    updater) updater_checks ;;
    *) echo "unknown mode ${mode}" >&2; exit 2 ;;
esac
exit "${failed}"
