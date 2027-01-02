import QtQuick
import QtQuick.Controls as QQC2
import org.kde.kirigami as Kirigami

Kirigami.FormLayout {
    id: page

    property string cfg_Scene
    property string cfg_SceneDefault: ""
    property alias formLayout: page

    readonly property var choices: [
        { value: "", text: i18n("Follow the time of day") },
        { value: "firstlight", text: i18n("First light") },
        { value: "daybreak", text: i18n("Daybreak") },
        { value: "morning", text: i18n("Morning") },
        { value: "noon", text: i18n("Noon") },
        { value: "afternoon", text: i18n("Afternoon") },
        { value: "sunset", text: i18n("Sunset") },
        { value: "dusk", text: i18n("Dusk") },
        { value: "night", text: i18n("Night") }
    ]

    QQC2.ComboBox {
        Kirigami.FormData.label: i18n("Light:")
        model: page.choices
        textRole: "text"
        valueRole: "value"
        currentIndex: Math.max(0, page.choices.findIndex(choice => choice.value === page.cfg_Scene))
        onActivated: page.cfg_Scene = currentValue
    }
}
