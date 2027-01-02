// The last few pixels of the taskbar, in the corner of the screen: a click
// moves the windows aside, another click brings them back.
import QtQuick
import QtQuick.Layouts
import org.kde.kirigami as Kirigami
import org.kde.kwindowsystem
import org.kde.plasma.core as PlasmaCore
import org.kde.plasma.plasmoid

PlasmoidItem {
    id: corner

    readonly property bool upright: Plasmoid.formFactor === PlasmaCore.Types.Vertical
    readonly property int thickness: Math.round(Kirigami.Units.gridUnit * 0.7)

    function toggle() {
        KWindowSystem.showingDesktop = !KWindowSystem.showingDesktop;
    }

    Layout.minimumWidth: upright ? 0 : thickness
    Layout.maximumWidth: upright ? Infinity : thickness
    Layout.minimumHeight: upright ? thickness : 0
    Layout.maximumHeight: upright ? thickness : Infinity
    preferredRepresentation: fullRepresentation
    toolTipMainText: KWindowSystem.showingDesktop ? i18n("Bring the windows back") : i18n("Show the desktop")
    toolTipSubText: ""
    activationTogglesExpanded: false
    Plasmoid.onActivated: toggle()

    Item {
        anchors.fill: parent

        // Reaches past the strip, so that the very corner of the screen works too
        MouseArea {
            id: area
            anchors {
                fill: parent
                topMargin: corner.upright ? 0 : -12
                leftMargin: corner.upright ? -12 : 0
                rightMargin: corner.upright ? -12 : -24
                bottomMargin: corner.upright ? -24 : -12
            }
            hoverEnabled: true
            onClicked: corner.toggle()
            Accessible.name: corner.toolTipMainText
            Accessible.role: Accessible.Button
        }

        Rectangle {
            anchors.centerIn: parent
            width: corner.upright ? parent.width * 0.5 : (area.containsMouse ? 4 : 3)
            height: corner.upright ? (area.containsMouse ? 4 : 3) : parent.height * 0.5
            radius: 2
            color: area.containsMouse || KWindowSystem.showingDesktop ? "#68c8f0" : Kirigami.Theme.textColor
            opacity: area.containsMouse || KWindowSystem.showingDesktop ? 1 : 0.28
            Behavior on opacity { NumberAnimation { duration: Kirigami.Units.shortDuration } }
        }
    }
}
