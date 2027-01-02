// A new user's wallpaper, and the Reimei logo on the app-menu button where the
// standard panel had to be used. The image build appends this file to the panel
// layout, so it runs once for each new user when their desktop is first created.
// It does not touch desktops that already exist (update-layout.js does).

try {
    desktops().forEach(reimeiWallpaper);
} catch (error) {
    print("Reimei: could not set the wallpaper: " + error);
}

try {
    panels().forEach(function (panel) {
        panel.widgets().forEach(function (widget) {
            if (widget.type === "org.kde.plasma.kickoff" || widget.type === "org.kde.plasma.kicker") {
                widget.currentConfigGroup = ["General"];
                widget.writeConfig("icon", "reimei-logo");
                widget.reloadConfig();
            }
        });
    });
} catch (error) {
    print("Reimei: could not set the app-menu icon: " + error);
}
