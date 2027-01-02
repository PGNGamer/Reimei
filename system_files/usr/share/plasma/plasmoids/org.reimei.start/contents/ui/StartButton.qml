import QtQuick
import QtQuick.Layouts
import org.kde.plasma.plasmoid
import org.kde.plasma.core as PlasmaCore
import org.kde.kirigami as Kirigami

MouseArea {
    id: button

    required property PlasmoidItem plasmoidItem
    readonly property bool vertical: Plasmoid.formFactor === PlasmaCore.Types.Vertical
    property bool wasOpen: false

    Layout.minimumWidth: vertical ? 0 : height
    Layout.maximumWidth: vertical ? Infinity : height
    Layout.minimumHeight: vertical ? width : 0
    Layout.maximumHeight: vertical ? width : Infinity
    implicitWidth: Kirigami.Units.iconSizes.large
    implicitHeight: Kirigami.Units.iconSizes.large

    hoverEnabled: true
    Accessible.name: i18n("Start")
    Accessible.role: Accessible.Button

    // the press itself closes an open menu, so remember that it was open
    onPressed: wasOpen = plasmoidItem.expanded
    onClicked: plasmoidItem.expanded = !wasOpen

    Rectangle {
        anchors.fill: parent
        anchors.margins: Math.round(parent.height * 0.06)
        radius: Math.round(height * 0.26)
        color: "#68c8f0"
        opacity: button.plasmoidItem.expanded ? 0.22 : (button.containsMouse ? 0.14 : 0)
        Behavior on opacity { NumberAnimation { duration: Kirigami.Units.shortDuration } }
    }
    Kirigami.Icon {
        id: logo
        anchors.centerIn: parent
        width: Math.round(Math.min(parent.width, parent.height) * 0.80)
        height: width
        source: Plasmoid.icon
        roundToIconSize: false
        scale: button.pressed ? 0.90 : (button.containsMouse ? 1.06 : 1)
        Behavior on scale { NumberAnimation { duration: Kirigami.Units.shortDuration; easing.type: Easing.OutCubic } }
    }
}
