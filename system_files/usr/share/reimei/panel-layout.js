// A new user's taskbar. The image build puts taskbar.js and this file in place of
// Plasma's default panel; it runs once for each new user. If Reimei's taskbar
// cannot be set up, the standard panel is used, so nobody ends up without one.

if (!reimeiTaskbar(reimeiApps)) {
    reimeiStandardPanel();
}
