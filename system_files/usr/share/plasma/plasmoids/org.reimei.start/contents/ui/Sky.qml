// The sky of the moment in a rounded card: the same picture as on the desktop
// (org.reimei.daybreak). If that is missing, a plain dawn gradient.
import QtQuick
import QtQuick.Effects

Item {
    id: card

    property real radius: 12

    Item {
        id: view
        anchors.fill: parent
        layer.enabled: true
        layer.effect: MultiEffect {
            maskEnabled: true
            maskSource: shape
            maskThresholdMin: 0.5
            maskSpreadAtMin: 1.0
        }

        Rectangle {
            anchors.fill: parent
            visible: land.status !== Loader.Ready
            gradient: Gradient {
                GradientStop { position: 0; color: "#0f2a43" }
                GradientStop { position: 0.7; color: "#1f6f93" }
                GradientStop { position: 1; color: "#f0b48c" }
            }
        }
        Loader {
            id: land
            anchors.fill: parent
            source: Qt.resolvedUrl("../../../../wallpapers/org.reimei.daybreak/contents/ui/Landscape.qml")
            onLoaded: item.keep = 0.56   // the horizon with the sky above it
        }
        // so that the words on it can be read at any hour
        Rectangle {
            anchors.fill: parent
            gradient: Gradient {
                orientation: Gradient.Horizontal
                GradientStop { position: 0; color: "#78070e15" }
                GradientStop { position: 0.65; color: "#1c070e15" }
                GradientStop { position: 1; color: "#00070e15" }
            }
        }
    }
    Rectangle {
        id: shape
        anchors.fill: parent
        radius: card.radius
        visible: false
        layer.enabled: true
    }
    Rectangle {
        anchors.fill: parent
        radius: card.radius
        color: "transparent"
        border.width: 1
        border.color: "#26ffffff"
    }
}
