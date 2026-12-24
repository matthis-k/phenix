import QtQuick
import qs.services

ActionButton {
    id: root

    property string iconName: "dialog-warning"
    property string fallbackIconName: iconName
    property color iconColor: Config.styling.text0

    implicitWidth: Config.controlMetrics.hitHeight
    implicitHeight: Config.controlMetrics.hitHeight
    opacity: enabled ? 1 : 0.55
    toolTipText: root.accessibleName

    contentItem: Icon {
        anchors.centerIn: parent
        source: root.iconSource.toString() !== "" ? root.iconSource : undefined
        iconName: root.iconName
        fallbackIconName: root.fallbackIconName
        color: root.iconColor
        implicitSize: 16
    }
}
