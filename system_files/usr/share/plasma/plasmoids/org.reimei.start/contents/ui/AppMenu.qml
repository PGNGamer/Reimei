// What a right click on an app offers: pin or unpin, and the app's own extra actions.
import QtQuick
import org.kde.plasma.extras as PlasmaExtras

Item {
    id: menus

    required property var host
    signal done()

    property var entries: []
    property var target: null

    visible: false

    // model and row of the app, and the item to open the menu at
    function open(model, row, favoriteId, actionList, item, x, y) {
        const pinned = host.apps.favoritesModel;
        const list = [];
        if (favoriteId) {
            const isPinned = pinned.isFavorite(favoriteId);
            list.push({
                text: isPinned ? i18n("Unpin from Start") : i18n("Pin to Start"),
                icon: isPinned ? "window-unpin" : "window-pin",
                run: () => isPinned ? pinned.removeFavorite(favoriteId) : pinned.addFavorite(favoriteId)
            });
        }
        for (const action of actionList ?? []) {
            if (action.type === "title") {
                continue;
            }
            list.push({
                text: action.text, icon: action.icon, separator: action.type === "separator",
                checkable: action.checkable, checked: action.checked, enabled: action.enabled,
                sub: action.subActions, run: () => menus.trigger(model, row, action)
            });
        }
        if (list.length > 0) {
            entries = list;
            menu.visualParent = item;
            menu.open(x, y);
        }
    }
    function trigger(model, row, action) {
        if (model.trigger(row, action.actionId, action.actionArgument)) {
            menus.done();
        }
    }

    PlasmaExtras.Menu {
        id: menu
        placement: PlasmaExtras.Menu.BottomPosedLeftAlignedPopup
    }
    Instantiator {
        model: menus.entries
        delegate: PlasmaExtras.MenuItem {
            required property var modelData
            text: modelData.text ?? ""
            icon: modelData.icon ?? null
            separator: modelData.separator ?? false
            checkable: modelData.checkable ?? false
            checked: modelData.checked ?? false
            enabled: modelData.enabled ?? true
            visible: !modelData.sub
            onClicked: modelData.run()
        }
        onObjectAdded: (index, object) => menu.addMenuItem(object)
        onObjectRemoved: (index, object) => menu.removeMenuItem(object)
    }
}
