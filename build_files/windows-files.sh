#!/bin/bash
# Files from Windows open with a double-click, on a fresh install and without
# anything to set up. Programs, scripts and shortcuts go to "Run Windows
# Program" (reimei-run-exe), disc images to reimei-open-disc; this file adds the
# parts for Office documents and sets which app opens what.
# Runs once, inside the image build, from build.sh section 3.

set -ouex pipefail

MIME_FILE=/etc/xdg/mimeapps.list

### Office documents ##########################################################
# LibreOffice is part of the system, so that Word, Excel and PowerPoint files
# open before anything has been downloaded.

dnf5 install -y --setopt=install_weak_deps=False \
    libreoffice-writer libreoffice-calc libreoffice-impress libreoffice-draw libreoffice-kf6
# Fonts with the same letter widths as Microsoft's Calibri and Cambria, so that
# documents keep their lines and pages. (Arial, Times New Roman and Courier New
# have theirs in Fedora's image already.)
dnf5 install -y google-carlito-fonts google-crosextra-caladea-fonts
fc-cache -f

### The tools the rest needs ##################################################
# wrestool and icotool take the icons out of Windows programs; Ark opens .zip,
# .7z, .rar and .cab with the next two; ntfs-3g reads and writes Windows drives

dnf5 install -y icoutils 7zip unar ntfs-3g ntfsprogs
command -v ark
command -v mount.ntfs

### Which app opens what ######################################################

# The menu entry of one LibreOffice program, whatever Fedora names it this time
office_entry() {
    local entry
    for entry in "/usr/share/applications/libreoffice-$1.desktop" "/usr/share/applications/org.libreoffice.LibreOffice.$1.desktop"; do
        if [[ -f "${entry}" ]]; then
            basename "${entry}"
            return 0
        fi
    done
    echo "LibreOffice's menu entry for $1 is missing" >&2
    return 1
}

# opens_with "apps, best first" type...
# The first app that is installed is used. Okular and the other Flathub apps
# arrive with the first internet connection, so what stands in for them until
# then comes after them.
declare -A DEFAULTS=()
opens_with() {
    local apps="$1" kind
    shift
    for kind in "$@"; do
        DEFAULTS["${kind}"]="${apps}"
    done
}

opens_with reimei-run-exe.desktop \
    application/x-ms-dos-executable application/x-msdownload application/vnd.microsoft.portable-executable \
    application/x-ms-ne-executable application/x-dosexec \
    application/x-msi application/microsoftpatch application/microsoftupdate \
    application/x-bat application/x-ms-shortcut application/x-mswinurl \
    text/x-ms-regedit text/vbscript text/vbscript.encode application/x-windows-script application/hta \
    application/vnd.ms-htmlhelp application/winhlp \
    application/appx application/appxbundle application/msix application/msixbundle application/appinstaller
opens_with reimei-open-disc.desktop \
    application/vnd.efi.iso application/vnd.efi.img
WRITER="$(office_entry writer)"
CALC="$(office_entry calc)"
IMPRESS="$(office_entry impress)"
DRAW="$(office_entry draw)"
opens_with "${WRITER}" \
    application/msword application/msword-template application/rtf \
    application/vnd.openxmlformats-officedocument.wordprocessingml.document \
    application/vnd.openxmlformats-officedocument.wordprocessingml.template \
    application/vnd.ms-word.document.macroEnabled.12 application/vnd.ms-word.template.macroEnabled.12 \
    application/vnd.ms-works application/x-mswrite application/vnd.wordperfect
opens_with "${CALC}" \
    application/vnd.ms-excel text/csv \
    application/vnd.openxmlformats-officedocument.spreadsheetml.sheet \
    application/vnd.openxmlformats-officedocument.spreadsheetml.template \
    application/vnd.ms-excel.sheet.macroEnabled.12 application/vnd.ms-excel.template.macroEnabled.12 \
    application/vnd.ms-excel.sheet.binary.macroEnabled.12
opens_with "${IMPRESS}" \
    application/vnd.ms-powerpoint \
    application/vnd.openxmlformats-officedocument.presentationml.presentation \
    application/vnd.openxmlformats-officedocument.presentationml.slideshow \
    application/vnd.openxmlformats-officedocument.presentationml.template \
    application/vnd.ms-powerpoint.presentation.macroEnabled.12 application/vnd.ms-powerpoint.slideshow.macroEnabled.12
opens_with "${DRAW}" \
    application/vnd.visio application/vnd.ms-visio.drawing.main+xml application/vnd.ms-publisher
opens_with org.kde.ark.desktop \
    application/zip application/vnd.rar application/x-7z-compressed application/vnd.ms-cab-compressed
opens_with org.kde.kwrite.desktop \
    text/plain text/x-log text/x-nfo application/x-powershell
opens_with org.kde.kfontview.desktop \
    font/ttf font/otf font/collection
# LibreOffice can edit pictures and PDFs too, but is not what should open them
opens_with "org.kde.okular.desktop;firefox.desktop" \
    application/pdf application/vnd.ms-xpsdocument application/oxps
opens_with "org.kde.gwenview.desktop;firefox.desktop" \
    image/png image/jpeg image/gif image/bmp image/webp image/svg+xml image/vnd.microsoft.icon
opens_with "org.kde.gwenview.desktop;${DRAW}" \
    image/tiff image/emf image/wmf

for kind in "${!DEFAULTS[@]}"; do
    kwriteconfig6 --file "${MIME_FILE}" --group "Default Applications" --key "${kind}" "${DEFAULTS[${kind}]}"
done
update-mime-database /usr/share/mime
update-desktop-database /usr/share/applications

### Stop the build if a double-click would not work ###########################

# Everything that is wrong is listed before the build stops
wrong=0

# What the desktop opens a kind of file with. (The whole answer is read first: a
# pipe into "grep -q" can end the build by closing early, exit 141.)
opener() {
    local answer
    answer="$(LC_ALL=C XDG_CURRENT_DESKTOP=KDE gio mime "$1" || :)"
    echo "${answer%%$'\n'*}"
}

# The desktop has to answer with one of the apps named above for each kind
command -v umu-run
set +x
for kind in "${!DEFAULTS[@]}"; do
    # Okular and Gwenview are not in the image, and Firefox is added later in
    # build.sh; tests/image-checks.sh looks at those on the running system
    [[ "${DEFAULTS[${kind}]}" != *";"* ]] || continue
    found="$(opener "${kind}")"
    if [[ "${found}" != *"${DEFAULTS[${kind}]}" ]]; then
        echo "${kind} should open with ${DEFAULTS[${kind}]}, but: ${found}" >&2
        wrong=1
    fi
done

# A file is recognised by its name; what it is taken for has to open right too
names=/tmp/reimei-file-names
mkdir -p "${names}"
while read -r app endings; do
    for ending in ${endings}; do
        printf 'x\n' >"${names}/file.${ending}"
        kind="$(gio info -a standard::fast-content-type "${names}/file.${ending}" | sed -n 's/.*fast-content-type: //p')"
        found="$(opener "${kind:-unknown}")"
        echo ".${ending}: ${kind:-unknown}, ${found##*: }"
        if [[ "${found}" != *"${app}" ]]; then
            echo ".${ending} (${kind:-unknown}) should open with ${app}, but: ${found}" >&2
            wrong=1
        fi
    done
done <<NAMES
reimei-run-exe.desktop exe EXE scr cpl dll msi MSI msp msu bat cmd CMD lnk url reg vbs vbe wsf hta chm hlp appx appxbundle msix msixbundle appinstaller
reimei-open-disc.desktop iso img
${WRITER} doc docx docm dotx rtf wps
${CALC} xls xlsx xlsm xlsb csv
${IMPRESS} ppt pps pptx ppsx pptm
${DRAW} vsd vsdx pub
org.kde.ark.desktop zip rar 7z cab
org.kde.kwrite.desktop txt log nfo ps1
org.kde.kfontview.desktop ttf ttc
NAMES
rm -rf "${names}"
set -x

# Documents made with Microsoft's fonts get a font of the same width
for pair in "Calibri=Carlito" "Cambria=Caladea" "Arial=Liberation Sans" "Times New Roman=Liberation Serif" "Courier New=Liberation Mono"; do
    found="$(fc-match -f '%{family[0]}' "${pair%%=*}")"
    echo "Font for ${pair%%=*}: ${found}"
    [[ "${found}" == "${pair#*=}" ]] || wrong=1
done
((!wrong))
