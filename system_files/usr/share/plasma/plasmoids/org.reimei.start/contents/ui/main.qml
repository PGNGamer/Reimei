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
    readonly property int favoriteIdRole: Qt.UserRole + 3   // (Plasma's launcher parts give it no name here)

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
            if (!Plasmoid.configuration.pinsChosen) {
                pinOurs();
                Plasmoid.configuration.pinsChosen = true;
            }
        }

        // For a user who has no pinned apps, or still exactly the ones that KDE and
        // Fedora begin with: those have another file manager, and no games
        function pinOurs() {
            const now = [];
            for (let i = 0; i < favoritesModel.count; ++i) {
                now.push(String(favoritesModel.data(favoritesModel.index(i, 0), start.favoriteIdRole)).replace(/^applications:/, ""));
            }
            const browser = ["preferred://browser", "firefox.desktop", "org.mozilla.firefox.desktop"];
            const always = ["systemsettings.desktop", "org.kde.dolphin.desktop", "org.kde.discover.desktop"];
            const sometimes = ["org.kde.kate.desktop", "org.kde.kwrite.desktop", "org.kde.konsole.desktop"];
            if (now.length > 0 && !(always.every(app => now.includes(app))
                    && now.every(app => browser.concat(always, sometimes).includes(app)))) {
                return;
            }
            const ours = Plasmoid.configuration.pinned;
            for (const app of now) {
                if (!ours.includes(app)) {
                    favoritesModel.removeFavorite("applications:" + app);
                }
            }
            favoritesModel.portOldFavorites(ours);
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
