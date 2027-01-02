// A new user's wallpaper, and the Reimei logo on the app-menu button where the
// standard panel had to be used. The image build appends this file to the panel
// layout, so it runs once for each new user when their desktop is first created,
// and again when someone adds a "Default Panel": a wallpaper the user picked stays.
// A screen that is connected later gets its wallpaper from the theme
// (look-and-feel/org.reimei.desktop/contents/plasmoidsetupscripts).

try {
    desktops().filter(reimeiOwnPicture).forEach(reimeiWallpaper);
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
