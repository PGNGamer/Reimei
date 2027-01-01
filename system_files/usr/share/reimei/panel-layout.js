// Reimei taskbar.
// Two floating pieces along the bottom edge: a dock in the middle (the Reimei
// button and the apps) and a small tray at the right (status icons and clock).
// The image build puts this in place of Plasma's default panel; it runs once
// for each new user. If anything here fails, the standard panel is used, so
// nobody ends up without a taskbar.

function reimeiTry(object, property, value) {
    // newer and older Plasma versions know different panel settings
    try { object[property] = value; } catch (error) { print("Reimei: panel has no " + property); }
}

var reimeiPanelsReady = false;
var reimeiDock = null;
var reimeiTray = null;
try {
    var reimeiHeight = 2 * Math.floor(gridUnit * 2.75 / 2);

    reimeiDock = new Panel;
    reimeiDock.location = "bottom";
    reimeiDock.height = reimeiHeight;
    reimeiTry(reimeiDock, "alignment", "center");
    reimeiTry(reimeiDock, "lengthMode", "fit");
    reimeiTry(reimeiDock, "floating", true);
    reimeiTry(reimeiDock, "hiding", "none");

    var reimeiMenu = reimeiDock.addWidget("org.kde.plasma.kickoff");
    reimeiMenu.currentConfigGroup = ["General"];
    reimeiMenu.writeConfig("icon", "reimei-logo");
    reimeiMenu.writeConfig("favoritesPortedToKAstats", true);

    var reimeiTasks = reimeiDock.addWidget("org.kde.plasma.icontasks");
    reimeiTasks.currentConfigGroup = ["General"];
    reimeiTasks.writeConfig("launchers", [
        "preferred://filemanager",
        "preferred://browser",
        "applications:steam.desktop",
        "applications:reimei-task-manager.desktop"
    ]);

    reimeiTray = new Panel;
    reimeiTray.location = "bottom";
    reimeiTray.height = reimeiHeight;
    reimeiTry(reimeiTray, "alignment", "right");
    reimeiTry(reimeiTray, "lengthMode", "fit");
    reimeiTry(reimeiTray, "floating", true);
    reimeiTry(reimeiTray, "hiding", "none");
    reimeiTray.addWidget("org.kde.plasma.systemtray");
    reimeiTray.addWidget("org.kde.plasma.digitalclock");

    reimeiPanelsReady = true;
} catch (error) {
    print("Reimei: the taskbar could not be set up, using the standard one: " + error);
    try { if (reimeiDock) { reimeiDock.remove(); } } catch (ignored) { }
    try { if (reimeiTray) { reimeiTray.remove(); } } catch (ignored) { }
}

if (!reimeiPanelsReady) {
    reimeiStandardPanel();
}
