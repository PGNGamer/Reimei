import QtQuick
import org.kde.plasma.plasmoid

WallpaperItem {
    id: root

    // Plasma keeps its loading screen up until the picture is there
    loading: !land.ready

    Rectangle {
        anchors.fill: parent
        color: "#071321"
    }
    Landscape {
        id: land
        anchors.fill: parent
        scene: root.configuration.Scene
        keep: 0.6
    }
}
