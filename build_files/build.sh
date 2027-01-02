#!/bin/bash
# Builds Reimei.
#
# The image starts as Fedora's KDE desktop (see the Containerfile). base.sh
# adds the gaming system under Reimei (Steam, codecs, umu-launcher, Flathub),
# this file adds everything that is Reimei's own, and graphics.sh adds the
# graphics driver of the image being built.
# Runs once, inside the image build. Nothing here runs on the installed PC.

set -ouex pipefail

OS_NAME="Reimei"
OS_HOSTNAME="reimei"
# The company that makes Reimei
OS_VENDOR="Kuraboshi"
# Which graphics driver this image carries: amd-intel, nvidia or nvidia-legacy
GRAPHICS="${GRAPHICS:-amd-intel}"

### 0. The system under Reimei ################################################

bash /ctx/base.sh

### 1. Reimei system files ####################################################

# Nothing Reimei ships may name a system it is not built on. The one exception
# is reimei-migrate, which has to name what it clears away on older installs.
if grep -rIli -E 'bazzite|ublue|universal ?blue' /ctx/system_files /ctx/base.sh /ctx/graphics.sh | grep -v '/usr/libexec/reimei-migrate$'; then
    echo "The files listed above still mention Bazzite or Universal Blue" >&2
    exit 1
fi

cp -avf /ctx/system_files/. /

# Set permissions here so they survive an upload from Windows or the GitHub
# website: programs can be run, everything else is an ordinary file.
while IFS= read -r file; do
    case "${file}" in
        usr/bin/* | usr/libexec/* | usr/sbin/*) chmod 0755 "/${file}" ;;
        *) chmod 0644 "/${file}" ;;
    esac
done < <(cd /ctx/system_files && find . -type f -printf '%P\n')

### 2. GE-Proton, built in ####################################################
# Steam comes with Valve's Proton. GE-Proton adds fixes and video codecs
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
# programs (umu-launcher, installed by base.sh) must be there, and the desktop must answer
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
# The system says it is Reimei, made by the company in OS_VENDOR, and that it
# is related to Fedora (ID_LIKE), which is what programs look at when they
# need to know how the system is put together.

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
set_os_release ID "${OS_HOSTNAME}"
set_os_release ID_LIKE "fedora"
set_os_release DEFAULT_HOSTNAME "${OS_HOSTNAME}"
set_os_release VENDOR_NAME "${OS_VENDOR}"
# Fedora's edition name, its bug tracker and its end-of-support date are not Reimei's
sed -i -E '/^(VARIANT|REDHAT_BUGZILLA_PRODUCT|REDHAT_BUGZILLA_PRODUCT_VERSION|REDHAT_SUPPORT_PRODUCT|REDHAT_SUPPORT_PRODUCT_VERSION|SUPPORT_END)=/d' /usr/lib/os-release

# Toolbox (containers for command-line tools) picks its default container from
# the system's name; tell it to use Fedora's.
mkdir -p /etc/containers
cat > /etc/containers/toolbox.conf <<TOOLBOX
[general]
distro = "fedora"
release = "$(rpm -E %fedora)"
TOOLBOX

### 5. Reimei desktop #########################################################
# The pictures and colours are in system_files/usr/share (made from
# branding/logo.png by tools/make-branding.py). This part switches them on.
#
# The desktop works like Windows (Start button and taskbar, tray and clock at the
# bottom right, window buttons at the top right, snapping and the Windows keys),
# looks as calm as a Mac (a floating glass dock, round corners, titles in the
# middle), and has the sunrise of the logo running through it:
#   usr/share/plasma/plasmoids/org.reimei.start       the Start button and its menu
#   usr/share/plasma/plasmoids/org.reimei.corner      the show-desktop corner
#   usr/share/plasma/desktoptheme/reimei              the glass (tools/make-theme.py)
#   usr/share/plasma/wallpapers/org.reimei.daybreak   the landscape that follows the
#                                                     time of day (tools/make-daybreak.py)
#   usr/share/icons/reimei                            icons (tools/make-icons.py)
#   usr/share/kwin/scripts/org.reimei.keys            Windows key with Up, Down and M
#   build_files/window-frame                          title bars, compiled below

WALLPAPER="file:///usr/share/wallpapers/Reimei/contents/images/3840x2160.jpg"
ACCENT="2,159,219" # the blue in the middle of the Reimei logo

# The Reimei theme (usr/share/plasma/look-and-feel/org.reimei.desktop) sets the
# colours, icons, panel style and loading screen together. At every sign-in
# Plasma writes the defaults of the theme named here into the user's settings,
# and those win over the system defaults set below, so it has to be Reimei's:
# with one of KDE's themes here, a new user would get KDE's colours.
REIMEI_LOOK=org.reimei.desktop
test -f "/usr/share/plasma/look-and-feel/${REIMEI_LOOK}/contents/defaults"
for config_dir in /etc/xdg /usr/share/kde-settings/kde-profile/default/xdg; do
    [[ -d "${config_dir}" ]] || continue
    kwriteconfig6 --file "${config_dir}/kdeglobals" --group KDE --key LookAndFeelPackage "${REIMEI_LOOK}"
    kwriteconfig6 --file "${config_dir}/ksplashrc" --group KSplash --key Engine KSplashQML
    kwriteconfig6 --file "${config_dir}/ksplashrc" --group KSplash --key Theme "${REIMEI_LOOK}"
done
# Panels and menus stay dark whatever colours a user picks
kwriteconfig6 --file /etc/xdg/plasmarc --group Theme --key name reimei
test -f /usr/share/plasma/desktoptheme/reimei/metadata.json
kwriteconfig6 --file /etc/xdg/kdeglobals --group Icons --key Theme reimei
test -f /usr/share/icons/reimei/index.theme
# Reimei's "kate" would also answer for Breeze's "kate-symbolic" (see
# tools/make-icons.py). Link in the longer names that Breeze has itself.
for picture in /usr/share/icons/reimei/scalable/*/*.svg; do
    while IFS= read -r longer; do
        link="${picture%/*}/${longer##*/}"
        if [[ ! -e "${link}" ]]; then ln -s "${longer}" "${link}"; fi
    done < <(find -L /usr/share/icons/breeze-dark -name "$(basename "${picture}" .svg)-*.svg" -type f | sort -t / -k 7,7nr)
done
test -L /usr/share/icons/reimei/scalable/apps/preferences-system-network.svg   # System Settings would show one picture for every page

# Windows: Reimei's own frame, with the buttons where Windows has them. Windows
# shrink into the dock when they are minimized, and the top left corner of the
# screen does nothing (KDE opens an overview there, which gets in the way of games).
bash /ctx/window-frame/install.sh
frame_key() { kwriteconfig6 --file /etc/xdg/kwinrc --group "$1" --key "$2" "$3"; }
frame_key org.kde.kdecoration2 library org.reimei.frame
frame_key org.kde.kdecoration2 theme Reimei
frame_key org.kde.kdecoration2 ButtonsOnLeft ""
frame_key org.kde.kdecoration2 ButtonsOnRight IAX
frame_key Plugins magiclampEnabled true
frame_key Plugins squashEnabled false
frame_key Plugins org.reimei.keysEnabled true
frame_key Effect-overview BorderActivate 9   # 9: no corner

# Keys as in Windows: Meta+E opens Reimei Files and Meta+R the Run box. In KDE
# they belong to Dolphin and to screen recording (which keeps Meta+Shift+R).
# The keys that belong to the window manager are set by /usr/libexec/reimei-look.
for folder in /usr/share/applications /usr/share/kglobalaccel; do
    for entry in org.kde.dolphin:'/^X-KDE-Shortcuts=Meta+E$/d' \
        org.kde.spectacle:'s/^X-KDE-Shortcuts=Meta+Shift+R,Meta+R$/X-KDE-Shortcuts=Meta+Shift+R/' \
        org.kde.krunner:'s/^X-KDE-Shortcuts=Alt+Space,Alt+F2,Search$/&,Meta+R/'; do
        file="${folder}/${entry%%:*}.desktop"
        if [[ -f "${file}" ]]; then sed -i -e "${entry#*:}" "${file}"; fi
    done
done
install -Dm 0644 /usr/share/applications/reimei-files.desktop /usr/share/kglobalaccel/reimei-files.desktop
# Stop the build if another app still asks for one of these keys, or nobody does
for key in Meta+E Meta+R; do
    owners="$(grep -lE "^X-KDE-Shortcuts=(.*,)?${key/+/\\+}(,|\$)" /usr/share/kglobalaccel/*.desktop | xargs -r -n 1 basename | sort -u | paste -sd ' ')"
    echo "${key} belongs to: ${owners}"
    case "${key}" in
        Meta+E) [[ "${owners}" == "reimei-files.desktop" ]] ;;
        Meta+R) [[ "${owners}" == "org.kde.krunner.desktop" ]] ;;
    esac
done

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

# Taskbar and wallpaper. Plasma runs its default panel layout once when a user's
# desktop is first created; Reimei's (usr/share/reimei/taskbar.js, a floating dock
# in the middle and a small tray at the right) takes its place. The standard panel
# is kept inside as a function and used if Reimei's cannot be set up.
LAYOUT=/usr/share/plasma/layout-templates/org.kde.plasma.desktop.defaultPanel/contents/layout.js
test -f "${LAYOUT}"
{
    echo "function reimeiStandardPanel() {"
    cat "${LAYOUT}"
    echo
    echo "}"
    cat /usr/share/reimei/taskbar.js /usr/share/reimei/panel-layout.js /usr/share/reimei/desktop-layout.js
} > /tmp/reimei-layout.js
install -m 0644 /tmp/reimei-layout.js "${LAYOUT}"
rm -f /tmp/reimei-layout.js
# Desktops that an earlier Reimei made: Plasma runs each file in this folder once
# for each user. A later change to the taskbar needs a new file name here.
PLASMA_UPDATES=/usr/share/plasma/shells/org.kde.plasma.desktop/contents/updates
mkdir -p "${PLASMA_UPDATES}"
cat /usr/share/reimei/taskbar.js /usr/share/reimei/update-layout.js > "${PLASMA_UPDATES}/reimei-look-1.js"

# Login screen background: the same landscape as the desktop and the lock screen
# (/etc/xdg/kscreenlockerrc), with the plain picture kept for the image plugin
LOGIN_DEFAULTS=/usr/lib/plasmalogin/defaults.conf
if [[ -f "${LOGIN_DEFAULTS}" ]]; then
    sed -i -E "s#^(Image|PreviewImage)=.*#\\1=${WALLPAPER}#" "${LOGIN_DEFAULTS}"
    kwriteconfig6 --file "${LOGIN_DEFAULTS}" --group Greeter --key WallpaperPluginId org.reimei.daybreak
    chmod 0644 "${LOGIN_DEFAULTS}"
fi
systemctl enable reimei-sign-in-picture.service   # an owner's own picture stays

# "About this System" page
kwriteconfig6 --file /etc/xdg/kcm-about-distrorc --group General --key LogoPath /usr/share/pixmaps/reimei-logo.png
kwriteconfig6 --file /etc/xdg/kcm-about-distrorc --group General --key Name "${OS_NAME}"
# The line under the name says who makes it
kwriteconfig6 --file /etc/xdg/kcm-about-distrorc --group General --key Variant "by ${OS_VENDOR}"

gtk-update-icon-cache -f /usr/share/icons/hicolor || :
gtk-update-icon-cache -f /usr/share/icons/reimei || :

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

# Show it: "rhgb" asks for the boot screen and "quiet" keeps the start-up text
# away. As part of the image, every PC gets these two and keeps them.
install -d /usr/lib/bootc/kargs.d
cat > /usr/lib/bootc/kargs.d/00-reimei.toml <<'KARGS'
kargs = ["rhgb", "quiet"]
KARGS

### 7. First-start setup (creates the account) ################################
# Like Windows' first start: the first time an installed PC boots, before any
# login, a setup wizard asks for language, keyboard, time zone and network, and
# creates the first user account. This is KDE's own Plasma Setup, which
# Fedora's KDE edition uses too.
# It runs once, and not at all if an account already exists.

dnf5 install -y plasma-setup
systemctl enable plasma-setup.service

### 8. Setup window ###########################################################
# reimei-setup shows the animated setup page (system_files/usr/share/reimei/setup)
# the first time each user signs in, after the first-start setup above. It is a small GTK window with a web view.

dnf5 install -y webkitgtk6.0 python3-gobject

### 9. First-boot apps ########################################################

systemctl enable reimei-first-boot-apps.service reimei-added-apps.service

### 10. One installer for every graphics card ##################################
# The installer carries the AMD/Intel image. After the first start,
# reimei-graphics-match looks at the PC's graphics card and, on an NVIDIA PC,
# downloads the image with the right NVIDIA driver; a restart switches to it.
# All three images carry this, so a PC also follows a later change of card.

systemctl enable reimei-graphics-match.timer

### 11. Firefox ###############################################################
# Firefox is part of the system itself, so it is there from the first start,
# before anything has been downloaded. It is Mozilla's own build, unpacked into
# /usr/lib/firefox (base.sh removes Fedora's package of it, so there is one
# Firefox). Each daily image build takes the current release, and Firefox's
# own updater is off because the system is read-only.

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
# Reimei is built on Fedora and KDE Plasma, but should not look like either.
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

# App-menu entries a Reimei PC does not need in its menu. They are hidden, not
# uninstalled: other parts of the system may call them, and the programs can
# still be started by name. Steam, the app store (Discover) and the everyday
# KDE apps stay. KDE's System Monitor is hidden because the Reimei Task Manager
# takes its place, and KDE's help app because Reimei Setup does.
HIDE_APPS=(
    org.kde.plasma-systemmonitor org.kde.khelpcenter
)
for app in "${HIDE_APPS[@]}"; do
    entry="/usr/share/applications/${app}.desktop"
    [[ -f "${entry}" ]] || { echo "No menu entry ${app} in this image"; continue; }
    sed -i -e '/^NoDisplay=/d' -e '0,/^\[Desktop Entry\]/s//[Desktop Entry]\nNoDisplay=true/' "${entry}"
done
# Anything else whose visible name says Fedora
for entry in /usr/share/applications/*.desktop; do
    name="$(grep -m 1 '^Name=' "${entry}" | cut -d= -f2- || :)"
    if [[ "${name,,}" == *fedora* ]]; then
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

# System information: no "(Kinoite)" after the version
sed -i -E 's/^(VERSION="[^"(]*[^ "(]) *\([^)]*\)"/\1"/' /usr/lib/os-release
kwriteconfig6 --file /etc/xdg/kcm-about-distrorc --group General --key Website "https://github.com/PGNGamer/Reimei"

echo "::group::Still to look at"
echo "--- autostart"; ls /etc/xdg/autostart /etc/skel/.config/autostart 2>/dev/null || :
echo "--- wallpapers"; ls /usr/share/wallpapers 2>/dev/null || :
echo "--- profile.d"; ls /etc/profile.d 2>/dev/null || :
echo "--- os-release"; cat /usr/lib/os-release
echo "--- files a user can come across that still say Fedora"
grep -rIli fedora /usr/share/applications /etc/xdg /etc/skel /usr/share/plasma/look-and-feel 2>/dev/null | head -n 80 || :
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

### 15. Updates ###############################################################
# A Reimei PC keeps itself up to date: reimei-update downloads the newest
# system image and app updates in the background, a few times a day, and the
# new system takes over at the next restart. Nothing restarts by itself.

systemctl enable reimei-update.timer
# The system's own update timers stay off, so there is one updater
systemctl disable bootc-fetch-apply-updates.timer rpm-ostreed-automatic.timer 2>/dev/null || :

# PCs installed before Reimei had its own base follow their update address "as the
# signature policy says", and bootc refuses to update those while the policy's
# general rule is to accept anything. So the general rule is to refuse, and each
# place images can come from is named. Reimei's images are not signed yet: this
# keeps updates coming, as in earlier versions, and does not check signatures.
policy=/etc/containers/policy.json
[[ -e "${policy}" ]] || policy=/usr/share/containers/policy.json
jq '.default = [{"type": "reject"}]
    | reduce ("docker", "docker-daemon", "docker-archive", "containers-storage", "oci", "oci-archive", "dir", "tarball", "atomic") as $from
        (.; .transports[$from][""] = [{"type": "insecureAcceptAnything"}])' "${policy}" > /tmp/policy.json
install -D -m 0644 /tmp/policy.json /etc/containers/policy.json
rm -f /tmp/policy.json
[[ "$(jq -r '.default[0].type + " " + .transports.docker[""][0].type' /etc/containers/policy.json)" == "reject insecureAcceptAnything" ]]

### 16. PCs installed before Reimei had its own base ##########################
# Those PCs get this image as an ordinary update. reimei-migrate runs once on
# them and clears away what the earlier base left in /etc.

systemctl enable reimei-migrate.service

# Their boot menu goes back to the old system by itself unless the new one
# reports a good start
command -v grub2-editenv
systemctl enable reimei-start-ok.service

# A second internal drive with games on it is there from the start, in the same
# place as in earlier versions
systemctl enable reimei-mount-drives.service

### 17. Graphics driver, then the start-up image ##############################

# The certificate a PC with Secure Boot on has to be told to trust, once, for what
# Reimei signs itself: the NVIDIA driver (sign-modules.sh) and Reimei's kernel.
# It is in every image, also while the kernel is Fedora's, so that a PC can be
# prepared before it needs it (reimei-secure-boot-key).
install -d /usr/share/reimei/secure-boot
openssl x509 -in /ctx/secure-boot/reimei.pem -outform der -out /usr/share/reimei/secure-boot/reimei.der
chmod 0644 /usr/share/reimei/secure-boot/reimei.der

bash /ctx/graphics.sh "${GRAPHICS}"
mkdir -p /usr/share/reimei
echo "${GRAPHICS}" > /usr/share/reimei/graphics

# ntsync lets Windows games use the kernel's own version of Windows' locks.
# Reimei's kernel has it built in; in Fedora's it is a part loaded at start
# (usr/lib/modules-load.d/reimei-ntsync.conf).
# The start-up image (initramfs) of every kernel is built last: it holds the
# boot logo from section 6 and must match the final set of drivers.
found_kernel=0
for modules_dir in /usr/lib/modules/*/; do
    kernel="$(basename "${modules_dir}")"
    [[ -f "${modules_dir}vmlinuz" ]] || continue
    found_kernel=1
    depmod -a "${kernel}"
    DRACUT_NO_XATTR=1 /usr/bin/dracut \
        --no-hostonly \
        --kver "${kernel}" \
        --reproducible \
        --tmpdir /tmp \
        -f "${modules_dir}initramfs.img"
    chmod 0600 "${modules_dir}initramfs.img"
    # The boot logo should be in it
    listing="$(lsinitrd "${modules_dir}initramfs.img" 2>/dev/null || :)"
    # NVIDIA's driver is signed after this (sign-modules.sh), so an unsigned copy
    # of it must not be in here
    [[ "${listing}" != */extra/nvidia* ]]
    if [[ "${listing}" != *"themes/reimei/watermark.png"* ]]; then
        echo "::warning title=Boot logo::The start-up image for ${kernel} does not list Reimei's boot logo."
    fi
done
((found_kernel))

# Whose key the kernel is signed with, for the image's label (see rechunk in the
# Justfile). A PC with Secure Boot on uses it to leave out a version it could not
# start (reimei-secure-boot-check). One of:
#   fedora           Fedora's own key, which PCs trust as they come
#   64 hex digits    Reimei's key, given by its certificate's SHA-256; a PC trusts
#                    it once the key was enrolled there
#   none             no signature, or one that no PC trusts (a kernel built outside
#                    Fedora gets a public test signature)
# kernel/install.sh leaves "none" or "reimei <SHA-256>" here when it put in Reimei's
# kernel. What counts is what is really on the kernel.
SIGNER=/usr/share/reimei/kernel-signer
claimed="$(cat "${SIGNER}" 2>/dev/null || :)"
command -v openssl
python3 - "${claimed#reimei }" /usr/lib/modules/*/vmlinuz > "${SIGNER}.new" <<'PY'
import hashlib
import re
import struct
import subprocess
import sys

def certificates(path):
    """(SHA-256, issuer) of each certificate in the signatures of a program the firmware starts."""
    data = open(path, "rb").read()
    pe = struct.unpack_from("<I", data, 0x3C)[0]
    assert data[pe:pe + 4] == b"PE\0\0", f"{path} is not a program the firmware can start"
    optional = pe + 24
    tables = optional + {0x10B: 96, 0x20B: 112}[struct.unpack_from("<H", data, optional)[0]]
    place, size = struct.unpack_from("<II", data, tables + 4 * 8)   # the certificate table
    found, end = [], place + size
    while size and place + 8 < end:
        length = struct.unpack_from("<I", data, place)[0]
        if length <= 8:
            break
        text = subprocess.run(["openssl", "pkcs7", "-inform", "DER", "-print_certs"], input=data[place + 8:place + length],
                              capture_output=True, check=True).stdout.decode()
        for issuer, pem in re.findall(r"issuer=(.*?)\n(-----BEGIN.*?END CERTIFICATE-----)", text, re.S):
            der = subprocess.run(["openssl", "x509", "-outform", "DER"], input=pem.encode(), capture_output=True, check=True).stdout
            found.append((hashlib.sha256(der).hexdigest(), issuer.strip()))
        place += (length + 7) & ~7
    return found

def signer(path, claimed):
    found = certificates(path)
    for fingerprint, issuer in found:
        print(f"{path}: signed by {fingerprint}, issued by {issuer}", file=sys.stderr)
    if any("Fedora Secure Boot CA" in issuer for _, issuer in found):
        return "fedora"
    if re.fullmatch("[0-9a-f]{64}", claimed) and claimed in (fingerprint for fingerprint, _ in found):
        return claimed
    return "none"

signers = {signer(path, sys.argv[1].strip().lower()) for path in sys.argv[2:]}
print(signers.pop() if len(signers) == 1 else "none")
PY
mv -f "${SIGNER}.new" "${SIGNER}"
echo "Kernel signed by: $(cat "${SIGNER}")"
# Fedora's kernel is always signed by Fedora; anything else means this looked wrong
[[ -n "${claimed}" || "$(cat "${SIGNER}")" == fedora ]]

### 18. Last look #############################################################
# No package from another system than Fedora and the sources named in base.sh,
# and a list of any file that names one, for the build log.

if rpm -qa | grep -i -E 'bazzite|ublue'; then
    echo "The packages listed above do not belong in Reimei" >&2
    exit 1
fi
test ! -e /usr/share/ublue-os
test ! -e /etc/bazzite
echo "::group::Files in the image that mention Bazzite or Universal Blue (other projects' own files; for reference)"
grep -rIl -i -E 'bazzite|ublue-os|universal blue' /etc /usr/bin /usr/libexec /usr/lib/systemd /usr/lib/udev /usr/share/applications /usr/share/plasma /usr/share/metainfo 2>/dev/null | head -n 60 || :
echo "::endgroup::"
echo "::group::Packages in the image"
rpm -qa --qf '%{NAME}-%{VERSION}-%{RELEASE}.%{ARCH} (%{VENDOR})\n' | sort
echo "::endgroup::"

# What the package manager left behind while building. These folders are filled
# by the running PC, so the image keeps them empty. The download setting from
# base.sh was for the build only.
rm -f /etc/dnf/libdnf5.conf.d/80-reimei-build.conf
rm -rf /var/lib/dnf/repos /run/dnf /run/setrans
