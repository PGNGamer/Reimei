// Reimei's taskbar and wallpaper, for Plasma's layout scripts.
// The image build puts this file in front of panel-layout.js and
// desktop-layout.js (a new user's desktop) and of update-layout.js (a desktop
// that was made by an earlier Reimei).
//
// The taskbar is two floating pieces of dark glass along the bottom edge: a dock
// in the middle (the Start button, the apps, the trash) and a tray at the right
// (status icons, clock, and the corner that shows the desktop).

function reimeiTry(object, property, value) {
    // newer and older Plasma versions know different panel settings
    if (!(property in object)) {
        print("Reimei: panel has no " + property);
        return;
    }
    try { object[property] = value; } catch (error) { print("Reimei: panel refused " + property + ": " + error); }
}

// "keep": leave out the settings that the widget already has
function reimeiGroup(widget, group, settings, keep) {
    widget.currentConfigGroup = [group];
    var present = keep ? widget.configKeys : [];
    for (var key in settings) {
        if (present.indexOf(key) < 0) {
            widget.writeConfig(key, settings[key]);
        }
    }
}

function reimeiPanel(alignment, height) {
    var panel = new Panel;
    panel.location = "bottom";
    panel.height = height;
    reimeiTry(panel, "alignment", alignment);
    reimeiTry(panel, "lengthMode", "fit");
    reimeiTry(panel, "floating", true);
    reimeiTry(panel, "hiding", "none");
    reimeiTry(panel, "opacity", "translucent");
    return panel;
}

// Apps in the dock. The dock leaves out the ones that are not installed.
var reimeiApps = [
    "preferred://filemanager",
    "preferred://browser",
    "applications:steam.desktop",
    "applications:org.kde.discover.desktop",
    "applications:systemsettings.desktop",
    "applications:reimei-task-manager.desktop"
];

var reimeiDockHeight = 64;   // room for icons of 48 pixels
var reimeiTrayHeight = 48;   // one row of status icons, as high as the Windows taskbar

// Each of these makes one piece; if it fails, it takes away what it made and throws.
function reimeiMakeDock(apps) {
    var dock = reimeiPanel("center", reimeiDockHeight);
    try {
        if (knownWidgetTypes.indexOf("org.reimei.start") >= 0) {
            dock.addWidget("org.reimei.start");
        } else {
            reimeiGroup(dock.addWidget("org.kde.plasma.kickoff"), "General", { icon: "reimei-logo", favoritesPortedToKAstats: true });
        }
        reimeiGroup(dock.addWidget("org.kde.plasma.icontasks"), "General", { launchers: apps, iconSpacing: 1 });
        if (knownWidgetTypes.indexOf("org.kde.plasma.trash") >= 0) {
            dock.addWidget("org.kde.plasma.trash");
        }
        return dock;
    } catch (error) {
        dock.remove();
        throw error;
    }
}

function reimeiMakeTray() {
    var tray = reimeiPanel("right", reimeiTrayHeight);
    try {
        tray.addWidget("org.kde.plasma.systemtray");
        reimeiClock(tray.addWidget("org.kde.plasma.digitalclock"));
        reimeiCorner(tray);
        return tray;
    } catch (error) {
        tray.remove();
        throw error;
    }
}

function reimeiClock(clock) {
    reimeiGroup(clock, "Appearance", {
        showDate: true, dateDisplayFormat: 2, dateFormat: "shortDate",
        // text of an ordinary size; by itself the clock grows with the taskbar
        autoFontAndSize: false, fontSize: 11, fontWeight: 500
    }, true);
}

function reimeiCorner(tray) {
    if (knownWidgetTypes.indexOf("org.reimei.corner") >= 0) {
        tray.addWidget("org.reimei.corner");
    }
}

// Makes the whole taskbar. If anything fails, nothing of it stays and it returns false.
function reimeiTaskbar(apps) {
    var dock = null;
    try {
        dock = reimeiMakeDock(apps);
        reimeiMakeTray();
        return true;
    } catch (error) {
        print("Reimei: the taskbar could not be set up: " + error);
        try { if (dock) { dock.remove(); } } catch (ignored) { }
        return false;
    }
}

// Does this desktop show a picture that came with the system, or none yet?
function reimeiOwnPicture(desktop) {
    if (desktop.wallpaperPlugin !== "org.kde.image") {
        return false;
    }
    desktop.currentConfigGroup = ["Wallpaper", "org.kde.image", "General"];
    var picture = String(desktop.readConfig("Image", ""));
    return picture === "" || /\/usr\/share\/wallpapers\/(Reimei|Next|Default)(\/|$)/.test(picture);
}

// The landscape that follows the time of day
function reimeiWallpaper(desktop) {
    // the still picture, for anyone who switches to picture wallpapers
    desktop.currentConfigGroup = ["Wallpaper", "org.kde.image", "General"];
    desktop.writeConfig("Image", "file:///usr/share/wallpapers/Reimei/contents/images/3840x2160.jpg");
    // (Plasma lists the kinds of wallpaper by their shown name)
    desktop.wallpaperPlugin = "Reimei Daybreak" in knownWallpaperPlugins() ? "org.reimei.daybreak" : "org.kde.image";
    desktop.reloadConfig();
}
