import QtQuick
import qs.services
import Phenix.Style as UI

UI.Surface {
    id: root

    objectName: "launcherShortcutHint"
    property string text: ""
    property bool active: false

    visible: text.length > 0
    opacity: active ? 1 : 0
    implicitWidth: visible ? label.implicitWidth + Config.spacing.xxs * 2 : 0
    implicitHeight: visible ? Math.min(20, Config.controlMetrics.hitHeight) : 0
    radius: Math.max(2, Math.min(Config.controlMetrics.outerRadius || 4, height / 2))
    color: Config.styling.bg4
    border.width: 0
    fillRole: "control"
    Accessible.name: text.length > 0 ? qsTr("Shortcut %1").arg(text) : ""

    Text {
        id: label
        objectName: "launcherShortcutHintText"
        anchors.centerIn: parent
        text: root.text
        textFormat: Text.PlainText
        color: Config.styling.text2
        font.pixelSize: 10
        font.bold: true
        elide: Text.ElideNone
    }
}
