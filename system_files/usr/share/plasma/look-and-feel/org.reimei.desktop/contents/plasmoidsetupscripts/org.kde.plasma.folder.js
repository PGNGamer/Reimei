// Plasma runs this for each new desktop: at the first sign-in, and when a screen is
// connected that it does not know yet. That one gets the landscape as well.
if ("Reimei Daybreak" in knownWallpaperPlugins()) {
    containment.wallpaperPlugin = "org.reimei.daybreak";
}
