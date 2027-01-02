// Brings today's taskbar and wallpaper to a desktop that an earlier Reimei made.
// The image build puts taskbar.js and this file into the folder of Plasma's
// update scripts; Plasma runs each of those once for each user, at sign-in.
//
// The pieces that are there are changed in place, so everything the user set
// stays: the pinned apps, the edge and the screen the taskbar is on, hiding, the
// clock, the status icons. A taskbar with other widgets in it, and a wallpaper
// the user picked, are not touched at all.

(function () {
    // With no screen on (a PC at a television that is off), Plasma cannot change a
    // panel, and trying ends it. Take this script off the list of finished ones:
    // it runs again at the next sign-in.
    if (screenCount === 0) {
        var updates = ConfigFile("plasmashellrc", "Updates");
        updates.writeEntry("performed", String(updates.readEntry("performed")).split(",").filter(function (script) {
            return !/\/reimei-look-\d+\.js$/.test(script);
        }).join(","));
        return;
    }

    function types(panel) {
        return panel.widgets().map(function (widget) { return widget.type; }).sort().join(" ");
    }
    function find(panel, type) {
        return panel.widgets().filter(function (widget) { return widget.type === type; })[0];
    }
    function glass(panel, height) {
        panel.height = height;   // one that the user resized keeps its own height
        if (panel.opacity === "adaptive") {
            reimeiTry(panel, "opacity", "translucent");
        }
    }

    // The Start button and the apps: add the trash, and today's apps where the
    // user never changed the pinned ones (an empty list is the user's choice)
    function renewDock(dock) {
        var start = find(dock, "org.reimei.start");
        var tasks = find(dock, "org.kde.plasma.icontasks");
        tasks.currentConfigGroup = ["General"];
        if (tasks.configKeys.indexOf("launchers") < 0 || String(tasks.readConfig("launchers", ""))
                === "preferred://filemanager,preferred://browser,applications:steam.desktop,applications:reimei-task-manager.desktop") {
            reimeiGroup(tasks, "General", { launchers: reimeiApps });
        }
        reimeiGroup(tasks, "General", { iconSpacing: 1 }, true);
        if (knownWidgetTypes.indexOf("org.kde.plasma.trash") >= 0) {
            dock.currentConfigGroup = ["General"];
            var order = String(dock.readConfig("AppletOrder", "")).split(";").filter(Boolean);
            if (order.indexOf(String(start.id)) < 0 || order.indexOf(String(tasks.id)) < 0) {
                order = [start.id, tasks.id];
            }
            order.push(dock.addWidget("org.kde.plasma.trash").id);
            dock.currentConfigGroup = ["General"];
            dock.writeConfig("AppletOrder", order.join(";"));
        }
        glass(dock, reimeiDockHeight);
    }
    function renewTray(tray) {
        reimeiClock(find(tray, "org.kde.plasma.digitalclock"));
        reimeiCorner(tray);
        glass(tray, reimeiTrayHeight);
    }

    // /usr/libexec/reimei-look has changed the taskbar's pieces already, before
    // Plasma started. Widgets must not be removed here, see there.
    try {
        panels().forEach(function (panel) {
            if (types(panel) === "org.kde.plasma.icontasks org.reimei.start") {
                renewDock(panel);
            } else if (types(panel) === "org.kde.plasma.digitalclock org.kde.plasma.systemtray") {
                renewTray(panel);
            }
        });
    } catch (error) {
        print("Reimei: the taskbar was left as it is: " + error);
    }

    try {
        desktops().forEach(function (desktop) {
            if (reimeiOwnPicture(desktop)) {
                reimeiWallpaper(desktop);
            }
        });
    } catch (error) {
        print("Reimei: the wallpaper was left as it is: " + error);
    }
})();
