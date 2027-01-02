// Reimei's loading screen: shown between signing in and the desktop.
// The same picture as the boot screen (logo on black, a little above the
// middle), so starting the PC looks like one screen from power-on to desktop.
import QtQuick

Rectangle {
    id: root
    color: "black"

    // Set by Plasma as the desktop loads: 1 at the start, 5 just before it closes
    property int stage

    Image {
        id: logo
        source: "file:///usr/share/pixmaps/reimei-logo.png"
        width: Math.round(Math.min(root.width, root.height) * 0.28)
        height: width
        sourceSize.width: 512
        sourceSize.height: 512
        fillMode: Image.PreserveAspectFit
        smooth: true
        mipmap: true
        x: Math.round((root.width - width) / 2)
        y: Math.round((root.height - height) * 0.45)
    }

    Row {
        spacing: 12
        anchors.horizontalCenter: parent.horizontalCenter
        y: Math.round(root.height * 0.8)

        Repeater {
            model: 3

            Rectangle {
                id: dot
                required property int index
                width: 8
                height: 8
                radius: 4
                color: "#029fdb"
                opacity: 0.25

                SequentialAnimation on opacity {
                    running: true
                    loops: Animation.Infinite
                    PauseAnimation { duration: dot.index * 180 }
                    NumberAnimation { to: 1; duration: 320; easing.type: Easing.InOutQuad }
                    NumberAnimation { to: 0.25; duration: 320; easing.type: Easing.InOutQuad }
                    PauseAnimation { duration: (3 - dot.index) * 180 }
                }
            }
        }
    }
}
