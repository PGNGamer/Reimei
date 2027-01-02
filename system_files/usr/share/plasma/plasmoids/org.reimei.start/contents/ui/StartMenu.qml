import QtQuick
import QtQuick.Controls as QQC2
import QtQuick.Layouts
import org.kde.plasma.plasmoid
import org.kde.plasma.components as PC3
import org.kde.plasma.extras as PlasmaExtras
import org.kde.kirigami as Kirigami
import org.kde.kirigamiaddons.components as KirigamiComponents
import org.kde.coreaddons as KCoreAddons
import org.kde.kcmutils as KCM
import "../../../../wallpapers/org.reimei.daybreak/contents/ui/sky.js" as Time

FocusScope {
    id: menu

    required property var host

    readonly property bool searching: search.text.trim().length > 0
    property bool showAll: false
    property date now: new Date()
    readonly property int columns: 6
    readonly property color ink: Kirigami.Theme.textColor
    readonly property color light: "#68c8f0"
    readonly property color quiet: Qt.alpha(ink, 0.68)

    Layout.minimumWidth: Kirigami.Units.gridUnit * 24
    Layout.preferredWidth: Kirigami.Units.gridUnit * 34
    Layout.maximumWidth: Kirigami.Units.gridUnit * 34
    Layout.minimumHeight: Kirigami.Units.gridUnit * 20
    // on a low screen it ends above the dock (64 pixels and the gaps around it)
    Layout.preferredHeight: Math.min(Kirigami.Units.gridUnit * 34, Screen.height - 64 - Kirigami.Units.gridUnit * 3)
    Layout.maximumHeight: Layout.preferredHeight
    focus: true

    function close() {
        host.expanded = false;
    }
    function launch(model, row) {
        if (model && row >= 0 && model.trigger(row, "", null)) {
            close();
        }
    }
    // power and session actions by Plasma's name for them
    function act(name) {
        for (let i = 0; i < system.count; ++i) {
            const entry = system.objectAt(i);
            if (entry.favoriteId === name) {
                close();
                host.power.trigger(entry.index, "", null);
                return;
            }
        }
    }
    function can(name) {
        for (let i = 0; i < system.count; ++i) {
            if (system.objectAt(i).favoriteId === name) {
                return true;
            }
        }
        return false;
    }

    // Plasma has these words in every language. In English, the ones Windows uses.
    function word(name, english, ours) {
        for (let i = 0; i < system.count; ++i) {
            const entry = system.objectAt(i);
            if (entry.favoriteId === name && entry.name && entry.name !== english) {
                return entry.name;
            }
        }
        return ours;
    }

    // Enter while the search is still running: the list shows what was found for
    // the letters before. Wait for the real results, but not for long.
    function launchFound() {
        const text = search.text.trim().toLowerCase();
        if (!host.results.querying || String(found.currentItem?.model.display ?? "").toLowerCase().includes(text)) {
            launch(found.model, Math.max(0, found.currentIndex));
        } else {
            patience.restart();
        }
    }
    function launchBest() {
        patience.stop();
        if (searching) {
            launch(found.model, Math.max(0, found.currentIndex));
        }
    }
    Timer {
        id: patience
        interval: 750
        onTriggered: menu.launchBest()
    }
    Connections {
        target: menu.host.results
        enabled: patience.running
        function onQueryFinished() {
            patience.stop();
            Qt.callLater(menu.launchBest);   // after the list has taken the results in
        }
    }

    // every opening starts the same way: pinned apps, empty search, ready to type
    Connections {
        target: menu.host
        function onExpandedChanged() {
            if (menu.host.expanded) {
                menu.now = new Date();
                search.forceActiveFocus(Qt.ShortcutFocusReason);
            } else {
                patience.stop();
                userMenu.close();
                powerMenu.close();
                search.clear();
                menu.showAll = false;
                pinnedGrid.currentIndex = -1;
                pinnedGrid.positionViewAtBeginning();
            }
        }
        function onSearchTextChanged() {
            if (search.text !== menu.host.searchText) {
                search.text = menu.host.searchText;
            }
        }
    }
    Component.onCompleted: {
        host.apps.refresh();   // the list of every app is made when the menu is first needed
        search.forceActiveFocus();
    }
    Timer {
        interval: 20000; repeat: true; running: menu.host.expanded
        onTriggered: menu.now = new Date()
    }

    KCoreAddons.KUser { id: user }
    Instantiator {
        id: system
        model: menu.host.power
        delegate: QtObject {
            required property int index
            required property var model
            readonly property string favoriteId: model.favoriteId ?? ""
            readonly property string name: model.display ?? ""
        }
    }
    AppMenu {
        id: appMenu
        host: menu.host
        onDone: menu.close()
    }

    // ---- one app, as a tile or as a line ----------------------------------

    component Highlight: Rectangle {
        property bool on: false
        property bool down: false
        radius: 10
        color: Qt.alpha(menu.light, down ? 0.26 : 0.16)
        opacity: on ? 1 : 0
        Behavior on opacity { NumberAnimation { duration: 90 } }
    }

    component AppTile: Item {
        id: tile
        required property int index
        required property var model
        readonly property var view: GridView.view
        width: view.cellWidth
        height: view.cellHeight
        Accessible.role: Accessible.Button
        Accessible.name: model.display

        Highlight {
            anchors.fill: parent
            anchors.margins: 3
            on: tileMouse.containsMouse || (tile.view.activeFocus && tile.view.currentIndex === tile.index)
            down: tileMouse.pressed
        }
        Kirigami.Icon {
            id: tileIcon
            anchors.horizontalCenter: parent.horizontalCenter
            y: Math.round(Kirigami.Units.gridUnit * 0.65)
            width: Kirigami.Units.iconSizes.large
            height: width
            source: tile.model.decoration
            animated: false
            scale: tileMouse.pressed ? 0.92 : 1
            Behavior on scale { NumberAnimation { duration: 90 } }
        }
        PC3.Label {
            anchors { top: tileIcon.bottom; topMargin: 5; left: parent.left; right: parent.right; leftMargin: 6; rightMargin: 6 }
            text: tile.model.display
            textFormat: Text.PlainText
            font: Kirigami.Theme.smallFont
            horizontalAlignment: Text.AlignHCenter
            wrapMode: Text.WordWrap
            maximumLineCount: 2
            elide: Text.ElideRight
            lineHeight: 0.95
        }
        MouseArea {
            id: tileMouse
            anchors.fill: parent
            hoverEnabled: true
            acceptedButtons: Qt.LeftButton | Qt.RightButton
            onClicked: mouse => mouse.button === Qt.RightButton
                ? appMenu.open(tile.view.model, tile.index, tile.model.favoriteId, tile.model.actionList, tile, mouse.x, mouse.y)
                : menu.launch(tile.view.model, tile.index)
        }
    }

    component AppLine: Item {
        id: line
        required property int index
        required property var model
        readonly property var view: ListView.view
        readonly property bool current: view.currentIndex === index && (view.activeFocus || view.alwaysCurrent)
        width: view.width - (view.QQC2.ScrollBar.vertical?.visible ? view.QQC2.ScrollBar.vertical.width : 0)
        height: Math.round(Kirigami.Units.gridUnit * 2.5)
        Accessible.role: Accessible.Button
        Accessible.name: model.display

        Highlight {
            anchors.fill: parent
            anchors.topMargin: 1
            anchors.bottomMargin: 1
            on: lineMouse.containsMouse || line.current
            down: lineMouse.pressed
        }
        RowLayout {
            anchors.fill: parent
            anchors.leftMargin: 10
            anchors.rightMargin: 10
            spacing: 12
            Kirigami.Icon {
                Layout.preferredWidth: Kirigami.Units.iconSizes.medium
                Layout.preferredHeight: Kirigami.Units.iconSizes.medium
                source: line.model.decoration
                animated: false
            }
            PC3.Label {
                Layout.fillWidth: true
                Layout.maximumWidth: implicitWidth + 1
                text: line.model.display
                textFormat: Text.PlainText
                elide: Text.ElideRight
            }
            PC3.Label {
                Layout.fillWidth: true
                visible: line.view.details && text.length > 0 && text !== line.model.display
                text: line.model.description ?? ""
                textFormat: Text.PlainText
                color: menu.quiet
                font: Kirigami.Theme.smallFont
                elide: Text.ElideRight
            }
            Item { Layout.fillWidth: true; Layout.preferredWidth: 0 }
        }
        MouseArea {
            id: lineMouse
            anchors.fill: parent
            hoverEnabled: true
            acceptedButtons: Qt.LeftButton | Qt.RightButton
            onClicked: mouse => mouse.button === Qt.RightButton
                ? appMenu.open(line.view.model, line.index, line.model.favoriteId, line.model.actionList, line, mouse.x, mouse.y)
                : menu.launch(line.view.model, line.index)
        }
    }

    component AppList: ListView {
        id: list
        property bool details: false
        property bool alwaysCurrent: false
        clip: true
        boundsBehavior: Flickable.StopAtBounds
        keyNavigationEnabled: true
        currentIndex: -1
        reuseItems: true
        QQC2.ScrollBar.vertical: PC3.ScrollBar {}
        section.delegate: PC3.Label {
            required property string section
            height: Math.round(Kirigami.Units.gridUnit * 1.7)
            leftPadding: 12
            verticalAlignment: Text.AlignVCenter
            text: section
            color: menu.light
            font.weight: Font.DemiBold
            font.pointSize: Kirigami.Theme.smallFont.pointSize
        }
        delegate: AppLine {}
        Keys.onReturnPressed: menu.launch(model, currentIndex)
        Keys.onEnterPressed: menu.launch(model, currentIndex)
    }

    component SmallButton: PC3.AbstractButton {
        id: small
        property string picture
        property bool menuOpen: false   // its tooltip would cover the menu
        implicitHeight: Math.round(Kirigami.Units.gridUnit * 1.9)
        implicitWidth: text && display !== PC3.AbstractButton.IconOnly ? words.implicitWidth + 24 : implicitHeight
        hoverEnabled: true
        background: Highlight {
            radius: height / 2
            on: small.hovered || small.visualFocus
            down: small.down
            Rectangle { anchors.fill: parent; radius: parent.radius; color: "transparent"; border.width: small.visualFocus ? 1 : 0; border.color: menu.light }
        }
        contentItem: Item {
            Kirigami.Icon {
                visible: small.picture.length > 0
                anchors.centerIn: parent
                width: Kirigami.Units.iconSizes.smallMedium
                height: width
                source: small.picture
                isMask: true
                color: menu.ink
            }
            PC3.Label {
                id: words
                visible: small.picture.length === 0
                anchors.centerIn: parent
                text: small.text
                font.pointSize: Kirigami.Theme.smallFont.pointSize
                font.weight: Font.DemiBold
            }
        }
        Accessible.name: text
        PC3.ToolTip.text: text
        PC3.ToolTip.visible: hovered && picture.length > 0 && !menuOpen
        PC3.ToolTip.delay: Kirigami.Units.toolTipDelay
        Keys.onReturnPressed: clicked()
        Keys.onEnterPressed: clicked()
    }

    // ---- the menu ----------------------------------------------------------

    // letters typed anywhere in the menu go to the search (Delete has a "letter" too)
    function isLetter(event) {
        const code = event.text.length > 0 ? event.text.charCodeAt(0) : 0;
        return code > 32 && !(code >= 127 && code < 160) && !(event.modifiers & (Qt.ControlModifier | Qt.AltModifier | Qt.MetaModifier));
    }
    Keys.onPressed: event => {
        if (event.key === Qt.Key_Escape) {
            if (menu.searching) {
                search.clear();
            } else if (menu.showAll) {
                menu.showAll = false;
            } else {
                menu.close();
            }
            event.accepted = true;
        } else if (event.key === Qt.Key_Backspace || isLetter(event)) {
            search.forceActiveFocus(Qt.ShortcutFocusReason);
            if (event.key === Qt.Key_Backspace) {
                search.remove(search.length - 1, search.length);
            } else {
                search.insert(search.length, event.text);
            }
            event.accepted = true;
        }
    }

    ColumnLayout {
        anchors.fill: parent
        spacing: Kirigami.Units.gridUnit * 0.5

        Sky {
            Layout.fillWidth: true
            Layout.preferredHeight: Kirigami.Units.gridUnit * 8.5
            radius: 12

            ColumnLayout {
                anchors { left: parent.left; right: parent.right; top: parent.top; margins: Kirigami.Units.gridUnit }
                spacing: 2
                PC3.Label {
                    Layout.fillWidth: true
                    readonly property string name: (user.fullName || user.loginName).split(" ")[0]
                    text: name ? i18nc("greeting, first name", "%1, %2", i18n(Time.greeting(menu.now)), name) : i18n(Time.greeting(menu.now))
                    textFormat: Text.PlainText
                    color: "#ffffff"
                    font.pointSize: Kirigami.Theme.defaultFont.pointSize * 1.9
                    font.weight: Font.DemiBold
                    elide: Text.ElideRight
                }
                PC3.Label {
                    text: menu.now.toLocaleDateString(Qt.locale(), Locale.LongFormat)
                    color: "#e0eef6"
                }
            }

            PC3.TextField {
                id: search
                anchors { left: parent.left; right: parent.right; bottom: parent.bottom; margins: Kirigami.Units.gridUnit * 0.8 }
                height: Math.round(Kirigami.Units.gridUnit * 2.2)
                leftPadding: height
                rightPadding: height
                placeholderText: i18n("Search apps, files and settings")
                placeholderTextColor: "#a9bccb"
                color: "#ffffff"
                focus: true
                onTextChanged: {
                    patience.stop();
                    menu.host.searchText = text;
                }
                background: Rectangle {
                    radius: height / 2
                    color: "#c40b151e"
                    border.width: 1
                    border.color: search.activeFocus ? menu.light : "#40ffffff"
                }
                Kirigami.Icon {
                    anchors { left: parent.left; leftMargin: 12; verticalCenter: parent.verticalCenter }
                    width: Kirigami.Units.iconSizes.small
                    height: width
                    source: "search-symbolic"
                    isMask: true
                    color: "#c9dbe7"
                }
                Accessible.name: placeholderText
                Keys.onPressed: event => {
                    const list = menu.searching ? found : (menu.showAll ? allList : pinnedGrid);
                    if (event.key === Qt.Key_Return || event.key === Qt.Key_Enter) {
                        if (menu.searching) {
                            menu.launchFound();
                        }
                        event.accepted = true;
                    } else if (event.key === Qt.Key_Down || (event.key === Qt.Key_Tab && !menu.searching)) {
                        if (menu.searching) {
                            patience.stop();
                            found.incrementCurrentIndex();
                        } else {
                            list.currentIndex = Math.max(0, list.currentIndex);
                            list.forceActiveFocus(Qt.TabFocusReason);
                        }
                        event.accepted = true;
                    } else if (event.key === Qt.Key_Up && menu.searching) {
                        patience.stop();
                        found.decrementCurrentIndex();
                        event.accepted = true;
                    } else if (event.key === Qt.Key_Escape) {
                        event.accepted = false;
                    }
                }
            }
        }

        RowLayout {
            Layout.fillWidth: true
            Layout.leftMargin: 10
            Layout.rightMargin: 4
            Layout.preferredHeight: Kirigami.Units.gridUnit * 1.9
            PC3.Label {
                Layout.fillWidth: true
                text: menu.searching ? i18n("Results") : (menu.showAll ? i18n("All apps") : i18n("Pinned"))
                font.weight: Font.DemiBold
            }
            SmallButton {
                visible: !menu.searching
                text: menu.showAll ? i18n("‹ Back") : i18n("All apps ›")
                onClicked: {
                    menu.showAll = !menu.showAll;
                    search.forceActiveFocus(Qt.ShortcutFocusReason);
                }
            }
        }

        Item {
            Layout.fillWidth: true
            Layout.fillHeight: true

            GridView {
                id: pinnedGrid
                anchors.fill: parent
                visible: !menu.searching && !menu.showAll
                clip: true
                model: menu.host.apps.favoritesModel
                cellWidth: Math.floor(width / menu.columns)
                cellHeight: Math.round(Kirigami.Units.gridUnit * 5.6)
                currentIndex: -1
                boundsBehavior: Flickable.StopAtBounds
                keyNavigationEnabled: true
                QQC2.ScrollBar.vertical: PC3.ScrollBar {}
                delegate: AppTile {}
                move: Transition { NumberAnimation { properties: "x,y"; duration: Kirigami.Units.shortDuration } }
                Keys.onReturnPressed: menu.launch(model, currentIndex)
                Keys.onEnterPressed: menu.launch(model, currentIndex)
                Keys.onUpPressed: event => {
                    if (currentIndex < menu.columns) {
                        currentIndex = -1;
                        search.forceActiveFocus(Qt.BacktabFocusReason);
                    } else {
                        event.accepted = false;
                    }
                }
                PlasmaExtras.PlaceholderMessage {
                    anchors.centerIn: parent
                    width: parent.width * 0.7
                    visible: pinnedGrid.count === 0
                    text: i18n("Nothing pinned yet")
                    explanation: i18n("Open All apps, right-click an app and choose Pin to Start.")
                }
            }

            AppList {
                id: allList
                anchors.fill: parent
                visible: !menu.searching && menu.showAll
                model: menu.host.apps.count > 0 ? menu.host.apps.modelForRow(0) : null
                section.property: "group"
                section.criteria: ViewSection.FirstCharacter
                Keys.onUpPressed: event => {
                    if (currentIndex <= 0) {
                        currentIndex = -1;
                        search.forceActiveFocus(Qt.BacktabFocusReason);
                    } else {
                        event.accepted = false;
                    }
                }
            }

            AppList {
                id: found
                anchors.fill: parent
                visible: menu.searching
                details: true
                alwaysCurrent: true
                reuseItems: false
                model: menu.host.results.count ? menu.host.results.modelForRow(0) : null
                section.property: "group"
                // results arrive bit by bit; the first one stays chosen until the arrow keys move
                onCountChanged: currentIndex = count > 0 ? Math.max(0, Math.min(currentIndex, count - 1)) : -1
                Connections {
                    target: search
                    function onTextChanged() { found.currentIndex = found.count > 0 ? 0 : -1; }
                }
                PlasmaExtras.PlaceholderMessage {
                    anchors.centerIn: parent
                    width: parent.width * 0.7
                    visible: menu.searching && found.count === 0 && !menu.host.results.querying
                    text: i18n("Nothing found")
                }
            }
        }

        Rectangle {
            Layout.fillWidth: true
            Layout.preferredHeight: 1
            color: Qt.alpha(menu.ink, 0.10)
        }

        RowLayout {
            Layout.fillWidth: true
            Layout.leftMargin: 2
            Layout.rightMargin: 2
            spacing: 4

            PC3.AbstractButton {
                id: me
                Layout.preferredHeight: Kirigami.Units.gridUnit * 2.3
                Layout.maximumWidth: menu.width * 0.6
                leftPadding: 5
                rightPadding: 14
                hoverEnabled: true
                background: Highlight { radius: height / 2; on: me.hovered || me.visualFocus || userMenu.opened; down: me.down }
                contentItem: RowLayout {
                    spacing: 10
                    KirigamiComponents.Avatar {
                        Layout.preferredWidth: Kirigami.Units.gridUnit * 1.7
                        Layout.preferredHeight: Kirigami.Units.gridUnit * 1.7
                        name: user.fullName || user.loginName
                        source: user.faceIconUrl
                        cache: false
                        color: "#029fdb"
                    }
                    PC3.Label {
                        Layout.fillWidth: true
                        text: user.fullName || user.loginName
                        textFormat: Text.PlainText
                        elide: Text.ElideRight
                    }
                }
                Accessible.name: i18n("Your account")
                onClicked: userMenu.open()
                Keys.onReturnPressed: clicked()

                PC3.Menu {
                    id: userMenu
                    y: -height - 6
                    PC3.MenuItem { text: i18n("Account settings"); icon.name: "user-identity"; onClicked: { menu.close(); KCM.KCMLauncher.openSystemSettings("kcm_users"); } }
                    PC3.MenuItem { text: menu.word("lock-screen", "Lock", i18n("Lock")); icon.name: "system-lock-screen"; onClicked: menu.act("lock-screen") }
                    PC3.MenuItem { text: menu.word("switch-user", "Switch User", i18n("Switch user")); icon.name: "system-switch-user"; visible: menu.can("switch-user"); height: visible ? implicitHeight : 0; onClicked: menu.act("switch-user") }
                    PC3.MenuItem { text: menu.word("logout", "Log Out", i18n("Sign out")); icon.name: "system-log-out"; onClicked: menu.act("logout") }
                }
            }
            Item { Layout.fillWidth: true }
            SmallButton {
                text: i18n("Settings")
                picture: "configure-symbolic"
                onClicked: { menu.close(); KCM.KCMLauncher.openSystemSettings(""); }
            }
            SmallButton {
                id: powerButton
                text: i18n("Power")
                picture: "system-shutdown-symbolic"
                menuOpen: powerMenu.visible
                onClicked: powerMenu.open()

                PC3.Menu {
                    id: powerMenu
                    x: parent.width - width
                    y: -height - 6
                    PC3.MenuItem { text: menu.word("suspend", "Sleep", i18n("Sleep")); icon.name: "system-suspend"; visible: menu.can("suspend"); height: visible ? implicitHeight : 0; onClicked: menu.act("suspend") }
                    PC3.MenuItem { text: menu.word("hibernate", "Hibernate", i18n("Hibernate")); icon.name: "system-suspend-hibernate"; visible: menu.can("hibernate"); height: visible ? implicitHeight : 0; onClicked: menu.act("hibernate") }
                    PC3.MenuItem { text: menu.word("shutdown", "Shut Down", i18n("Shut down")); icon.name: "system-shutdown"; onClicked: menu.act("shutdown") }
                    PC3.MenuItem { text: menu.word("reboot", "Restart", i18n("Restart")); icon.name: "system-reboot"; onClicked: menu.act("reboot") }
                }
            }
        }
    }
}
