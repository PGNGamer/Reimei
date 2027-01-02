// The Start button and its menu. The apps, the search and the power actions come
// from Plasma's own launcher parts; the menu itself is Reimei's.
import QtQuick
import QtQuick.Layouts
import org.kde.plasma.plasmoid
import org.kde.plasma.core as PlasmaCore
import org.kde.plasma.private.kicker as Kicker
import org.kde.kirigami as Kirigami

PlasmoidItem {
    id: start

    property string searchText: ""

    readonly property Kicker.RootModel apps: Kicker.RootModel {
        autoPopulate: false
        appletInterface: start
        appNameFormat: 0
        flat: true
        sorted: true
        showSeparators: false
        showTopLevelItems: true
        showAllApps: true
        showAllAppsCategorized: false
        showRecentApps: false
        showRecentDocs: false
        showPowerSession: false
        showFavoritesPlaceholder: false

        Component.onCompleted: {
            // One list of pinned apps per user, whichever taskbar the button is on. Plasma
            // shares it with its own menu: what was pinned there is pinned here as well.
            favoritesModel.initForClient("org.reimei.start.favorites");
            if (!Plasmoid.configuration.pinnedDone) {
                if (favoritesModel.count < 1) {
                    favoritesModel.portOldFavorites(Plasmoid.configuration.pinned);
                }
                Plasmoid.configuration.pinnedDone = true;
            }
        }
    }

    readonly property Kicker.RunnerModel results: Kicker.RunnerModel {
        appletInterface: start
        mergeResults: true
        favoritesModel: start.apps.favoritesModel
        query: start.searchText
        onRequestUpdateQuery: query => start.searchText = query
    }

    readonly property Kicker.SystemModel power: Kicker.SystemModel {
        favoritesModel: start.apps.systemFavoritesModel
    }

    readonly property Kicker.ProcessRunner menuEditor: Kicker.ProcessRunner {}

    Plasmoid.icon: Plasmoid.configuration.icon
    Plasmoid.contextualActions: [
        PlasmaCore.Action {
            text: i18n("Edit Apps…")
            icon.name: "kmenuedit"
            visible: Plasmoid.immutability !== PlasmaCore.Types.SystemImmutable
            onTriggered: start.menuEditor.runMenuEditor()
        }
    ]
    toolTipMainText: i18n("Start")
    toolTipSubText: ""

    // always the button, also where there would be room for the whole menu
    preferredRepresentation: compactRepresentation
    compactRepresentation: StartButton {
        plasmoidItem: start
    }
    fullRepresentation: StartMenu {
        host: start
    }

    Component.onCompleted: Plasmoid.activationTogglesExpanded = true
}
