// Brings today's taskbar and wallpaper to a desktop that an earlier Reimei made.
// The image build puts taskbar.js and this file into the folder of Plasma's
// update scripts; Plasma runs each of those once for each user, at sign-in.
// Only a taskbar that is still as it was set up is replaced. One that the user
// rearranged, and a wallpaper they picked, stay as they are.

(function () {
    function types(panel) {
        return panel.widgets().map(function (widget) { return widget.type; }).join(" ");
    }
    function only(panel, allowed) {
        return panel.widgets().every(function (widget) { return allowed.indexOf(widget.type) >= 0; });
    }
    function pinned(panel) {
        var found = null;
        panel.widgets().forEach(function (widget) {
            if (widget.type === "org.kde.plasma.icontasks") {
                widget.currentConfigGroup = ["General"];
                found = widget.readConfig("launchers", null);
            }
        });
        return typeof found === "string" ? found.split(",").filter(Boolean) : found;
    }

    try {
        var all = panels();
        var apps = null;
        var replace = false;
        if (all.length === 2 && all.some(function (panel) { return types(panel) === "org.kde.plasma.kickoff org.kde.plasma.icontasks"; })
            && all.some(function (panel) { return types(panel) === "org.kde.plasma.systemtray org.kde.plasma.digitalclock"; })) {
            // Reimei's first dock and tray: keep what the user pinned
            replace = true;
            all.forEach(function (panel) { apps = apps || pinned(panel); });
            if (!apps || apps.join() === "preferred://filemanager,preferred://browser,applications:steam.desktop,applications:reimei-task-manager.desktop") {
                apps = reimeiApps;
            }
        } else if (all.length === 1 && all[0].location === "bottom" && types(all[0]).indexOf("org.kde.plasma.kickoff") === 0
            && only(all[0], ["org.kde.plasma.kickoff", "org.kde.plasma.pager", "org.kde.plasma.icontasks", "org.kde.plasma.marginsseparator",
                "org.kde.plasma.systemtray", "org.kde.plasma.digitalclock", "org.kde.plasma.showdesktop"])) {
            // the standard panel, from before Reimei had its own
            replace = true;
            apps = pinned(all[0]);
            apps = apps && apps.length > 0 ? apps : reimeiApps;
        }
        if (replace && reimeiTaskbar(apps)) {
            all.forEach(function (panel) { panel.remove(); });
        }
    } catch (error) {
        print("Reimei: the taskbar was left as it is: " + error);
    }

    try {
        desktops().forEach(function (desktop) {
            if (desktop.wallpaperPlugin !== "org.kde.image") {
                return;
            }
            desktop.currentConfigGroup = ["Wallpaper", "org.kde.image", "General"];
            var picture = String(desktop.readConfig("Image", ""));
            if (picture === "" || /\/usr\/share\/wallpapers\/(Reimei|Next|Default)(\/|$)/.test(picture)) {
                reimeiWallpaper(desktop);
            }
        });
    } catch (error) {
        print("Reimei: the wallpaper was left as it is: " + error);
    }
})();
