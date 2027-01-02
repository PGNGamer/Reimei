// Reimei desktop defaults.
// The image build appends this file to Plasma's default panel layout, so it
// runs once for each new user when their desktop is first created. It does
// not touch desktops that already exist.

try {
    // Reimei wallpaper on every screen
    const reimeiDesktops = desktops();
    for (let i = 0; i < reimeiDesktops.length; ++i) {
        const desktop = reimeiDesktops[i];
        desktop.wallpaperPlugin = "org.kde.image";
        desktop.currentConfigGroup = ["Wallpaper", "org.kde.image", "General"];
        desktop.writeConfig("Image", "file:///usr/share/wallpapers/Reimei/contents/images/3840x2160.jpg");
        desktop.reloadConfig();
    }
} catch (error) {
    print("Reimei: could not set the wallpaper: " + error);
}

try {
    // Reimei logo on the app-menu button
    const reimeiPanels = panels();
    for (let i = 0; i < reimeiPanels.length; ++i) {
        const widgets = reimeiPanels[i].widgets();
        for (let j = 0; j < widgets.length; ++j) {
            const widget = widgets[j];
            if (widget.type === "org.kde.plasma.kickoff" || widget.type === "org.kde.plasma.kicker") {
                widget.currentConfigGroup = ["General"];
                widget.writeConfig("icon", "reimei-logo");
                widget.reloadConfig();
            }
        }
    }
} catch (error) {
    print("Reimei: could not set the app-menu icon: " + error);
}
