// The landscape at this moment: two pictures, one fading into the other, and the
// sun on its way across. Changes once a minute, so it costs next to nothing.
// The desktop, the lock screen and the top of the Start menu all show this.
import QtQuick
import QtQuick.Effects
import "sky.js" as Sky

Item {
    id: land

    // empty: follow the clock
    property string scene: ""
    property var moment: new Date()
    readonly property var sky: scene && Sky.names.indexOf(scene) >= 0 ? Sky.fixed(scene) : Sky.at(moment)
    readonly property bool ready: first.status === Image.Ready && (sky.blend === 0 || second.status === Image.Ready)
    // which part of the picture to keep when it does not fit: 0 top, 1 bottom
    property real keep: 0.5
    property size pictureSize: Qt.size(width, height)

    clip: true

    function picture(name) {
        return Qt.resolvedUrl("../images/" + name + ".jpg");
    }

    Timer {
        interval: 60000
        repeat: true
        running: land.visible && land.scene === ""
        triggeredOnStart: true
        onTriggered: land.moment = new Date()
    }

    Item {
        id: canvas
        // as large as needed to cover everything at 16:9
        readonly property real cover: Math.max(land.width / 16, land.height / 9)
        width: cover * 16
        height: cover * 9
        x: (land.width - width) / 2
        y: (land.height - height) * land.keep

        Image {
            id: first
            anchors.fill: parent
            source: land.picture(land.sky.from)
            sourceSize.width: Math.ceil(canvas.width * Screen.devicePixelRatio)
            asynchronous: true
            retainWhileLoading: true
            smooth: true
        }
        Image {
            id: second
            anchors.fill: parent
            source: land.sky.blend > 0 ? land.picture(land.sky.to) : ""
            sourceSize.width: Math.ceil(canvas.width * Screen.devicePixelRatio)
            opacity: status === Image.Ready ? land.sky.blend : 0
            asynchronous: true
            retainWhileLoading: true
            smooth: true
        }
        Item {
            id: sun
            // 1 when it touches the horizon: warmer, and behind the hills
            readonly property real low: Math.max(0, Math.min(1, 1 - land.sky.sunY / 0.17))
            visible: land.sky.sunY > -0.12
            width: canvas.height * 0.30
            height: width
            x: land.sky.sunX * canvas.width - width / 2
            y: (Sky.horizon - land.sky.sunY) * canvas.height - height / 2
            layer.enabled: low > 0
            layer.effect: MultiEffect {
                maskEnabled: true
                maskSource: gap
                maskThresholdMin: 0.5
                maskSpreadAtMin: 1.0
            }

            Image {
                anchors.fill: parent
                source: Qt.resolvedUrl("../images/sun.png")
                smooth: true
            }
            Image {
                anchors.fill: parent
                source: sun.low > 0 ? Qt.resolvedUrl("../images/sun-low.png") : ""
                opacity: sun.low
                smooth: true
            }
        }
        // the part of the sky that the sun is in front of
        ShaderEffectSource {
            id: gap
            width: sun.width
            height: sun.height
            visible: false
            sourceItem: sun.low > 0 ? heaven : null
            sourceRect: Qt.rect(sun.x, sun.y, sun.width, sun.height)
        }
        Image {
            id: heaven
            anchors.fill: parent
            visible: false
            source: sun.visible && sun.low > 0 ? Qt.resolvedUrl("../images/sky.png") : ""
            smooth: true
        }
    }
}
