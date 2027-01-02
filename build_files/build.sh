#!/bin/bash
# Turns a Bazzite desktop image into Reimei.
# Runs once, inside the image build. Nothing here runs on the installed PC.

set -ouex pipefail

OS_NAME="Reimei"
OS_HOSTNAME="reimei"

### 1. Reimei system files ####################################################

cp -avf /ctx/system_files/. /

# Set permissions here so they survive an upload from Windows or the GitHub website
chmod 0755 \
    /usr/libexec/reimei-first-boot-apps \
    /usr/libexec/reimei-windows-shortcuts \
    /usr/libexec/reimei-rename \
    /usr/bin/reimei-run-exe \
    /usr/bin/reimei-setup \
    /usr/bin/reimei-files \
    /usr/bin/reimei-task-manager
chmod 0644 \
    /usr/lib/systemd/system/reimei-first-boot-apps.service \
    /usr/share/applications/reimei-*.desktop \
    /usr/share/reimei/flatpaks.list \
    /usr/share/reimei/desktop-layout.js \
    /usr/share/reimei/setup/index.html \
    /etc/xdg/autostart/reimei-setup.desktop \
    /etc/xdg/plasma-workspace/env/reimei-rename.sh \
    /etc/xdg/kscreenlockerrc \
    /usr/share/fonts/reimei-sans/*.ttf \
    /usr/share/fontconfig/conf.avail/51-reimei-sans.conf

### 2. GE-Proton, built in ####################################################
# Bazzite ships Steam with Valve's Proton. GE-Proton adds fixes and video codecs
# for Windows games that the stock Proton does not run yet. Putting it in the
# image means it is there on first boot and updates with every OS update.

GE_REPO="https://github.com/GloriousEggroll/proton-ge-custom"

# Newest releases first. A release can exist for a while before its files are
# uploaded, and the file names have changed between versions, so this reads each
# release's own file list and takes the first release that has a download.
GE_TAGS="$(curl -fsSL --retry 3 "${GE_REPO}/releases.atom" | grep -oE 'releases/tag/GE-Proton[0-9]+-[0-9]+' | sed 's|.*/||' | awk '!seen[$0]++ && ++count <= 6')"
if [[ -z "${GE_TAGS}" ]]; then
    echo "Could not read the list of GE-Proton releases" >&2
    exit 1
fi

GE_TAG="" GE_FILE="" GE_SUM=""
for tag in ${GE_TAGS}; do
    files="$(curl -fsSL --retry 3 "${GE_REPO}/releases/expanded_assets/${tag}" |
        grep -oE "releases/download/${tag}/[^\"]+" | sed 's|.*/||' | sort -u || :)"
    echo "GE-Proton ${tag} files: ${files//$'\n'/ }"
    archives="$(grep -E '\.tar\.(gz|xz|zst)$' <<<"${files}" | grep -viE 'aarch64|arm64' || :)"
    # Prefer the plain name, then an x86_64 build, then whatever archive is left
    GE_FILE="$(grep -m 1 -E "^${tag}\.tar\." <<<"${archives}" || :)"
    [[ -n "${GE_FILE}" ]] || GE_FILE="$(grep -m 1 -iE 'x86_64|amd64' <<<"${archives}" || :)"
    [[ -n "${GE_FILE}" ]] || GE_FILE="$(head -n 1 <<<"${archives}")"
    if [[ -n "${GE_FILE}" ]]; then
        GE_TAG="${tag}"
        base="${GE_FILE%.tar.*}"
        GE_SUM="$(grep -m 1 -E "^${base}\.sha512sum$" <<<"${files}" || :)"
        break
    fi
done
if [[ -z "${GE_TAG}" ]]; then
    echo "None of the newest GE-Proton releases has a download yet" >&2
    exit 1
fi

curl -fL --retry 3 -o "/tmp/${GE_FILE}" "${GE_REPO}/releases/download/${GE_TAG}/${GE_FILE}"
if [[ -n "${GE_SUM}" ]]; then
    curl -fL --retry 3 -o "/tmp/${GE_SUM}" "${GE_REPO}/releases/download/${GE_TAG}/${GE_SUM}"
    (cd /tmp && sha512sum -c "${GE_SUM}")
else
    echo "This GE-Proton release publishes no checksum file; continuing without that check" >&2
fi

# Steam looks in this folder for extra compatibility tools on every start
mkdir -p /usr/share/steam/compatibilitytools.d
# (awk reads the whole list; stopping early would break the pipe and fail the build)
GE_DIR="$(tar -tf "/tmp/${GE_FILE}" | awk -F/ 'NR == 1 { name = $1 } END { print name }')"
tar -xf "/tmp/${GE_FILE}" --no-same-owner -C /usr/share/steam/compatibilitytools.d
test -x "/usr/share/steam/compatibilitytools.d/${GE_DIR}/proton"
rm -f "/tmp/${GE_FILE}" "/tmp/${GE_SUM:-none}"

### 3. Windows programs (.exe and .msi) #######################################
# The tools themselves are in system_files (reimei-run-exe and
# reimei-windows-shortcuts). Here: the icon extractor they use, and making
# them the default when a .exe or .msi is double-clicked.

# wrestool and icotool, used to give installed Windows programs their own icons
dnf5 install -y icoutils

MIME_FILE=/etc/xdg/mimeapps.list
if ! grep -qs '^\[Default Applications\]' "${MIME_FILE}"; then
    mkdir -p "$(dirname "${MIME_FILE}")"
    printf '[Default Applications]\n' >>"${MIME_FILE}"
fi
for mime in \
    application/x-ms-dos-executable \
    application/x-msdownload \
    application/vnd.microsoft.portable-executable \
    application/x-msi; do
    if ! grep -q "^${mime}=" "${MIME_FILE}"; then
        sed -i "/^\[Default Applications\]/a ${mime}=reimei-run-exe.desktop" "${MIME_FILE}"
    fi
done

# Stop the build if a double-click would not work: the tool that runs Windows
# programs (part of Bazzite) must be there, and the desktop must answer
# "Run Windows Program" for each kind of .exe and for .msi. x-dosexec is an
# old MS-DOS .exe; it has no line above and is found through its parent type.
command -v umu-run
for mime in \
    application/x-ms-dos-executable \
    application/x-msdownload \
    application/vnd.microsoft.portable-executable \
    application/x-dosexec \
    application/x-msi; do
    # Read the whole answer first: a pipe into "grep -q" can end the build by
    # closing early (exit 141).
    answer="$(LC_ALL=C gio mime "${mime}")"
    [[ "${answer%%$'\n'*}" == *reimei-run-exe.desktop ]]
done

### 4. Name ###################################################################
# Only the names people see are changed. ID stays "bazzite" and
# /usr/share/ublue-os/image-info.json is left alone, because Bazzite's own
# hardware setup, Steam and update scripts read them.

set_os_release() {
    local key="$1" value="$2" file=/usr/lib/os-release
    if grep -q "^${key}=" "${file}"; then
        sed -i "s|^${key}=.*|${key}=\"${value}\"|" "${file}"
    else
        echo "${key}=\"${value}\"" >>"${file}"
    fi
}

set_os_release NAME "${OS_NAME}"
set_os_release PRETTY_NAME "${OS_NAME}"
set_os_release DEFAULT_HOSTNAME "${OS_HOSTNAME}"
sed -i -E "s|^BOOTLOADER_NAME=\"?Bazzite|BOOTLOADER_NAME=\"${OS_NAME}|" /usr/lib/os-release

### 5. Reimei desktop #########################################################
# The pictures and colours are in system_files/usr/share (made from
# branding/logo.png by tools/make-branding.py). This part switches them on.

WALLPAPER="file:///usr/share/wallpapers/Reimei/contents/images/3840x2160.jpg"
ACCENT="2,159,219" # the blue in the middle of the Reimei logo

# Colours: the Reimei scheme (deep blue-black with the logo's blue) as the
# default for every new user. Written to each system defaults folder KDE reads.
for config_dir in /etc/xdg /usr/share/kde-settings/kde-profile/default/xdg; do
    [[ -d "${config_dir}" ]] || continue
    kwriteconfig6 --file "${config_dir}/kdeglobals" --group General --key ColorScheme Reimei
    kwriteconfig6 --file "${config_dir}/kdeglobals" --group General --key AccentColor "${ACCENT}"
    kwriteconfig6 --file "${config_dir}/kdeglobals" --group General --key accentColorFromWallpaper false
done

# Font: Reimei Sans (drawn by tools/make-font.py) for the desktop, its menus,
# window titles, and the sign-in and lock screens. Text in fixed-width places
# such as the terminal keeps the base system's font. Like the colours, this is
# the default for new users; anyone can pick another font in System Settings.
ln -sf /usr/share/fontconfig/conf.avail/51-reimei-sans.conf /etc/fonts/conf.d/51-reimei-sans.conf
fc-cache -f
UI_FONT="Reimei Sans"
qt_font() { echo "${UI_FONT},$1,-1,5,400,0,0,0,0,0,0,0,0,0,0,1"; }
for config_dir in /etc/xdg /usr/share/kde-settings/kde-profile/default/xdg; do
    [[ -d "${config_dir}" ]] || continue
    for key in font menuFont toolBarFont; do
        kwriteconfig6 --file "${config_dir}/kdeglobals" --group General --key "${key}" "$(qt_font 10)"
    done
    kwriteconfig6 --file "${config_dir}/kdeglobals" --group General --key smallestReadableFont "$(qt_font 8)"
    kwriteconfig6 --file "${config_dir}/kdeglobals" --group WM --key activeFont "$(qt_font 10)"
done

# Stop the build if programs that ask for the system font would not get it
for generic in sans-serif system-ui; do
    found="$(fc-match -f '%{family[0]}' "${generic}")"
    echo "Font for ${generic}: ${found}"
    [[ "${found}" == "${UI_FONT}" ]]
done
# Reimei Sans has the Latin alphabet only; other writing comes from other fonts.
# Make sure the image has one for each of these languages, so nothing shows as boxes.
no_font=""
for lang in ja ko zh-cn zh-tw ru uk el ar he th hi; do
    fonts="$(fc-list ":lang=${lang}" family | sort -u | head -n 3 | paste -sd ';')"
    echo "Fonts for ${lang}: ${fonts:-none}"
    [[ -n "${fonts}" ]] || no_font+=" ${lang}"
done
if [[ -n "${no_font}" ]]; then
    echo "No font for:${no_font}. Adding the Noto fonts."
    dnf5 install -y google-noto-sans-cjk-vf-fonts google-noto-sans-vf-fonts google-noto-sans-arabic-vf-fonts \
        google-noto-sans-hebrew-vf-fonts google-noto-sans-thai-vf-fonts google-noto-sans-devanagari-vf-fonts
    fc-cache -f
    for lang in ${no_font}; do
        [[ -n "$(fc-list ":lang=${lang}" family | head -n 1)" ]]
    done
fi

# Taskbar and wallpaper for new users. Plasma runs this file once when a user's
# desktop is first created. Reimei's taskbar (usr/share/reimei/panel-layout.js:
# a floating dock in the middle, a small tray at the right) takes the place of
# the standard panel; the standard one is kept inside as a function and used if
# Reimei's cannot be set up. The wallpaper part follows.
LAYOUT=/usr/share/plasma/layout-templates/org.kde.plasma.desktop.defaultPanel/contents/layout.js
test -f "${LAYOUT}"
{
    echo "function reimeiStandardPanel() {"
    cat "${LAYOUT}"
    echo
    echo "}"
    cat /usr/share/reimei/panel-layout.js
    cat /usr/share/reimei/desktop-layout.js
} > /tmp/reimei-layout.js
install -m 0644 /tmp/reimei-layout.js "${LAYOUT}"
rm -f /tmp/reimei-layout.js

# Login screen background (the lock screen is set by /etc/xdg/kscreenlockerrc)
LOGIN_DEFAULTS=/usr/lib/plasmalogin/defaults.conf
if [[ -f "${LOGIN_DEFAULTS}" ]]; then
    sed -i -E "s#^(Image|PreviewImage)=.*#\\1=${WALLPAPER}#" "${LOGIN_DEFAULTS}"
fi

# "About this System" page
kwriteconfig6 --file /etc/xdg/kcm-about-distrorc --group General --key LogoPath /usr/share/pixmaps/reimei-logo.png
kwriteconfig6 --file /etc/xdg/kcm-about-distrorc --group General --key Name "${OS_NAME}"

gtk-update-icon-cache -f /usr/share/icons/hicolor || :

### 6. Boot logo ##############################################################
# A Plymouth theme named "reimei": a copy of the standard spinner theme with
# the Reimei logo in the middle of a black screen and the spinner below it.
# The boot screen is stored inside the initramfs, so that is rebuilt at the end.

SPINNER=/usr/share/plymouth/themes/spinner
THEME=/usr/share/plymouth/themes/reimei
test -f "${SPINNER}/spinner.plymouth"

# Start from a full copy of the spinner theme, then put the Reimei logo back on top
cp -R "${SPINNER}/." "${THEME}/"
cp -f /ctx/system_files/usr/share/plymouth/themes/reimei/watermark.png "${THEME}/watermark.png"
mv "${THEME}/spinner.plymouth" "${THEME}/reimei.plymouth"

set_theme_key() {
    local key="$1" value="$2" file="${THEME}/reimei.plymouth"
    if grep -q "^${key}=" "${file}"; then
        sed -i "s|^${key}=.*|${key}=${value}|" "${file}"
    else
        sed -i "/^\\[two-step\\]/a ${key}=${value}" "${file}"
    fi
}

set_theme_key Name "Reimei"
set_theme_key ImageDir "${THEME}"
set_theme_key WatermarkHorizontalAlignment .5
set_theme_key WatermarkVerticalAlignment .45
set_theme_key HorizontalAlignment .5
set_theme_key VerticalAlignment .8
set_theme_key BackgroundStartColor 0x000000
set_theme_key BackgroundEndColor 0x000000

plymouth-set-default-theme reimei

# Rebuild the initramfs with the same options Bazzite uses for its own
for modules_dir in /usr/lib/modules/*/; do
    kernel="$(basename "${modules_dir}")"
    [[ -f "${modules_dir}initramfs.img" ]] || continue
    DRACUT_NO_XATTR=1 /usr/bin/dracut \
        --no-hostonly \
        --kver "${kernel}" \
        --reproducible \
        --tmpdir /tmp \
        --add fido2 \
        -f "${modules_dir}initramfs.img"
    chmod 0600 "${modules_dir}initramfs.img"
done

### 7. First-start setup (creates the account) ################################
# Like Windows' first start: the first time an installed PC boots, before any
# login, a setup wizard asks for language, keyboard, time zone and network, and
# creates the first user account. This is KDE's own Plasma Setup. Fedora's KDE
# edition uses it; Bazzite removes it because its installer creates the user.
# It runs once, and not at all if an account already exists.

dnf5 install -y plasma-setup
systemctl enable plasma-setup.service

### 8. Setup window ###########################################################
# reimei-setup shows the animated setup page (system_files/usr/share/reimei/setup)
# the first time each user signs in, after the first-start setup above. It is a small GTK window with a web view.

dnf5 install -y webkitgtk6.0 python3-gobject

# Bazzite opens its own welcome app (Bazzite Portal) at first sign-in. Reimei
# Setup takes that place; the Portal stays in the app menu.
rm -f /etc/skel/.config/autostart/bazzite-portal.desktop

### 9. First-boot apps ########################################################

systemctl enable reimei-first-boot-apps.service

### 10. One installer for every graphics card ##################################
# The installer carries the AMD/Intel image. After the first start,
# reimei-graphics-match looks at the PC's graphics card and, on an NVIDIA PC,
# downloads the image with the right NVIDIA driver; a restart switches to it.
# All three images carry this, so a PC also follows a later change of card.

systemctl enable reimei-graphics-match.timer

### 11. Firefox ###############################################################
# Firefox is part of the system itself, so it is there from the first start,
# before anything has been downloaded. It is Mozilla's own build, unpacked into
# /usr/lib/firefox: Fedora's package cannot be installed next to the video
# codecs Bazzite ships. Each daily image build takes the current release, and
# Firefox's own updater is off because the system is read-only.

FIREFOX_URL="$(curl --fail --silent --show-error --retry 3 --head 'https://download.mozilla.org/?product=firefox-latest-ssl&os=linux64&lang=en-US' \
    | tr -d '\r' | awk 'tolower($1) == "location:" { print $2 }' | tail -n 1)"
FIREFOX_VERSION="$(sed -E 's#.*/releases/([^/]+)/.*#\1#' <<< "${FIREFOX_URL}")"
FIREFOX_FILE="$(basename "${FIREFOX_URL}")"
echo "Firefox ${FIREFOX_VERSION}: ${FIREFOX_URL}"
[[ "${FIREFOX_URL}" == https://*mozilla*/releases/*/linux-x86_64/en-US/firefox-*.tar.* ]]
curl --fail --silent --show-error --location --retry 3 -o "/tmp/${FIREFOX_FILE}" "${FIREFOX_URL}"
# Mozilla publishes the SHA-256 of every file of a release
FIREFOX_SUM="$(curl --fail --silent --show-error --location --retry 3 "https://ftp.mozilla.org/pub/firefox/releases/${FIREFOX_VERSION}/SHA256SUMS" \
    | awk -v f="linux-x86_64/en-US/${FIREFOX_FILE}" '$2 == f { print $1 }')"
test -n "${FIREFOX_SUM}"
echo "${FIREFOX_SUM}  /tmp/${FIREFOX_FILE}" | sha256sum --check
rm -rf /usr/lib/firefox
tar -xf "/tmp/${FIREFOX_FILE}" -C /usr/lib
rm -f "/tmp/${FIREFOX_FILE}"
test -x /usr/lib/firefox/firefox
ln -sf /usr/lib/firefox/firefox /usr/bin/firefox
mkdir -p /usr/lib/firefox/distribution
cat > /usr/lib/firefox/distribution/policies.json <<'POLICY'
{
  "policies": {
    "DisableAppUpdate": true,
    "DontCheckDefaultBrowser": true
  }
}
POLICY
install -Dm 0644 /usr/lib/firefox/browser/chrome/icons/default/default128.png /usr/share/icons/hicolor/128x128/apps/firefox.png
install -Dm 0644 /usr/lib/firefox/browser/chrome/icons/default/default48.png /usr/share/icons/hicolor/48x48/apps/firefox.png
cat > /usr/share/applications/firefox.desktop <<'DESKTOP'
[Desktop Entry]
Type=Application
Name=Firefox
GenericName=Web Browser
Comment=Browse the web
Exec=firefox %u
Icon=firefox
Terminal=false
Categories=Network;WebBrowser;
MimeType=text/html;application/xhtml+xml;x-scheme-handler/http;x-scheme-handler/https;
StartupNotify=true
StartupWMClass=firefox
Actions=new-window;new-private-window;

[Desktop Action new-window]
Name=New Window
Exec=firefox --new-window %u

[Desktop Action new-private-window]
Name=New Private Window
Exec=firefox --private-window %u
DESKTOP
# Every library Firefox needs must already be in the image; stop the build if one is missing
# (its own libraries are beside it, which is where it looks for them)
if LD_LIBRARY_PATH=/usr/lib/firefox ldd /usr/lib/firefox/libxul.so /usr/lib/firefox/firefox-bin | grep 'not found'; then
    echo "Firefox is missing the libraries listed above" >&2
    exit 1
fi
gtk-update-icon-cache -f /usr/share/icons/hicolor || :
for kind in x-scheme-handler/http x-scheme-handler/https text/html application/xhtml+xml; do
    kwriteconfig6 --file /etc/xdg/mimeapps.list --group "Default Applications" --key "${kind}" firefox.desktop
done

### 12. Its own OS ############################################################
# Reimei is built on Bazzite and KDE Plasma, but should not look like either.
# This part takes their names and welcome screens out of what a user sees.
# What still mentions them is printed at the end, for the next round.

# Links in system information point at Reimei
sed -i \
    -e 's|^HOME_URL=.*|HOME_URL="https://github.com/PGNGamer/Reimei"|' \
    -e 's|^DOCUMENTATION_URL=.*|DOCUMENTATION_URL="https://github.com/PGNGamer/Reimei#readme"|' \
    -e 's|^SUPPORT_URL=.*|SUPPORT_URL="https://github.com/PGNGamer/Reimei/issues"|' \
    -e 's|^BUG_REPORT_URL=.*|BUG_REPORT_URL="https://github.com/PGNGamer/Reimei/issues"|' \
    -e 's|^LOGO=.*|LOGO=reimei-logo|' \
    /usr/lib/os-release

echo "::group::Apps in the base image (file | name)"
for entry in /usr/share/applications/*.desktop; do
    printf '%s | %s\n' "$(basename "${entry}")" "$(grep -m 1 '^Name=' "${entry}" | cut -d= -f2-)"
done
echo "::endgroup::"

# App-menu entries that are Bazzite's own (its welcome app, documentation and
# forum links) or extras Bazzite adds that a Reimei PC does not need in its menu
# (Android container, terminal monitors, developer tools). They are hidden, not
# uninstalled: other parts of the system may call them, and the programs can
# still be started by name. Steam, the app store (Bazaar), the system updater
# and the everyday KDE apps stay. KDE's System Monitor is hidden because the
# Reimei Task Manager takes its place.
HIDE_APPS=(
    bazzite-documentation discourse io.github.ublue_os.yafti_gtk
    Waydroid waydroid-container-restart waydroid.app.install waydroid.market
    bbrew btop nvtop btrfs-assistant cardwire-gui webapp-manager
    org.kde.plasma-systemmonitor org.kde.khelpcenter
)
for app in "${HIDE_APPS[@]}"; do
    entry="/usr/share/applications/${app}.desktop"
    [[ -f "${entry}" ]] || { echo "No menu entry ${app} in this image"; continue; }
    sed -i -e '/^NoDisplay=/d' -e '0,/^\[Desktop Entry\]/s//[Desktop Entry]\nNoDisplay=true/' "${entry}"
done
# Anything else whose visible name says Bazzite
for entry in /usr/share/applications/*.desktop; do
    name="$(grep -m 1 '^Name=' "${entry}" | cut -d= -f2- || :)"
    if [[ "${name,,}" == *bazzite* ]]; then
        echo "Hiding the menu entry $(basename "${entry}") (${name})"
        sed -i -e '/^NoDisplay=/d' -e '0,/^\[Desktop Entry\]/s//[Desktop Entry]\nNoDisplay=true/' "${entry}"
    fi
done

# Reimei Task Manager is the task manager. It is in the app menu and on the
# taskbar, and its menu entry asks for Ctrl+Shift+Esc and Meta+Esc. KDE's
# System Monitor (hidden above, still installed) claims Meta+Esc in two files,
# and the one in the kglobalaccel folder is read first, so the key would keep
# opening it. Its claim is removed, and Reimei's entry is put in that folder too.
for entry in /usr/share/applications/org.kde.plasma-systemmonitor.desktop \
    /usr/share/kglobalaccel/org.kde.plasma-systemmonitor.desktop; do
    [[ -f "${entry}" ]] || { echo "No ${entry} in this image"; continue; }
    sed -i -e '/^X-KDE-Shortcuts=/d' -e '/^X-KDE-Migrate-Shortcut=/d' "${entry}"
done
install -Dm 0644 /usr/share/applications/reimei-task-manager.desktop /usr/share/kglobalaccel/reimei-task-manager.desktop
# Stop the build if the Task Manager cannot read this system or its window parts are missing
/usr/bin/reimei-task-manager --sample >/dev/null
/usr/bin/reimei-task-manager --specs >/dev/null
test -f /usr/share/reimei/task-manager/index.html
ls /usr/lib64/girepository-1.0/WebKit-6.0.typelib /usr/lib64/girepository-1.0/Gtk-4.0.typelib
if grep -rls '^X-KDE-Shortcuts=.*Meta+Esc' /usr/share/applications /usr/share/kglobalaccel | grep -v reimei-task-manager; then
    echo "Another app still claims Meta+Esc (listed above)" >&2
    exit 1
fi

# No welcome windows other than Reimei Setup
rm -f /etc/xdg/autostart/org.kde.plasma-welcome.desktop
find /etc/skel/.config/autostart /etc/xdg/autostart -maxdepth 1 -iname '*bazzite*' -print -delete 2>/dev/null || :

# No "Plasma" start-up screen between sign-in and the desktop
kwriteconfig6 --file /etc/xdg/ksplashrc --group KSplash --key Engine none
kwriteconfig6 --file /etc/xdg/ksplashrc --group KSplash --key Theme None

# The desktop is called Reimei where the sign-in screen lists it
for session in /usr/share/wayland-sessions/plasma*.desktop /usr/share/xsessions/plasma*.desktop; do
    [[ -f "${session}" ]] || continue
    sed -i -e '/^Name\[/d' -e '/^Comment\[/d' -e 's/^Name=.*/Name=Reimei/' -e 's/^Comment=.*/Comment=The Reimei desktop/' "${session}"
done

# Only Reimei's wallpapers in the wallpaper chooser. "Next" and "Default" are the
# names Plasma falls back to, so they point at Reimei's.
find /usr/share/wallpapers -mindepth 1 -maxdepth 1 ! -name 'Reimei*' -exec rm -rf {} +
ln -s Reimei /usr/share/wallpapers/Next
ln -s Reimei /usr/share/wallpapers/Default

# The terminal opens without Bazzite's greeting
rm -f /etc/profile.d/user-motd.sh /etc/profile.d/bazzite-neofetch.sh

# System information: no "(Kinoite)" after the version, no Bazzite lines on the About page
sed -i -E 's/^(VERSION="[^"(]*[^ "(]) *\([^)]*\)"/\1"/' /usr/lib/os-release
sed -i '/[Bb]azzite/d' /etc/xdg/kcm-about-distrorc
kwriteconfig6 --file /etc/xdg/kcm-about-distrorc --group General --key Website "https://github.com/PGNGamer/Reimei"

echo "::group::Still to look at"
echo "--- autostart"; ls /etc/xdg/autostart /etc/skel/.config/autostart 2>/dev/null || :
echo "--- wallpapers"; ls /usr/share/wallpapers 2>/dev/null || :
echo "--- ublue-os files"; ls /usr/share/ublue-os 2>/dev/null || :
echo "--- profile.d"; ls /etc/profile.d 2>/dev/null || :
echo "--- os-release"; cat /usr/lib/os-release
echo "--- files that still mention Bazzite"
grep -rIli bazzite /usr/share/applications /etc/xdg /etc/skel /etc/profile.d /usr/share/plasma /usr/share/ublue-os 2>/dev/null | head -n 80 || :
echo "::endgroup::"

### 13. Reimei's own first start ##############################################
# On a new PC's first start, before the sign-in screen, Reimei shows its own
# screens to connect to Wi-Fi and create the first account
# (reimei-first-start.service, shown full screen by "cage", a display server
# that shows one window). KDE's first-start setup from section 7 stays
# installed as the fallback: it runs only if Reimei's did not create an account.

dnf5 install -y cage
systemctl enable reimei-first-start.service

echo "::group::KDE first-start setup, for reference"
systemctl cat plasma-setup.service || :
rpm -ql plasma-setup | grep -v -E '/locale/|\.mo$|/doc/|/licenses/' | head -n 60 || :
echo "::endgroup::"

### 14. Reimei Files ##########################################################
# Reimei's own file manager (system_files/usr/bin/reimei-files, with its page in
# /usr/share/reimei/files). It uses the same window parts as the Task Manager
# (section 8 installs them) and standard Linux tools for drives. Here it
# becomes what opens folders, which is also what the taskbar's file-manager
# pin starts. "Show in folder" in other apps reaches it through
# /usr/share/dbus-1/services/org.freedesktop.FileManager1.service.
# KDE's Dolphin stays installed and in the app menu as the fallback.

dnf5 install -y udisks2 util-linux
chmod 0644 /usr/share/applications/reimei-files.desktop /usr/share/reimei/files/index.html \
    /usr/share/dbus-1/services/org.freedesktop.FileManager1.service
kwriteconfig6 --file /etc/xdg/mimeapps.list --group "Default Applications" --key inode/directory reimei-files.desktop
# stop the build if the program has a mistake in it
python3 -c 'import ast; ast.parse(open("/usr/bin/reimei-files").read())'
reimei-files --help >/dev/null
gtk-update-icon-cache -f /usr/share/icons/hicolor || :
