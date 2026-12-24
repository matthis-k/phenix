import QtQuick
import qs.services

ActionButton {
    id: root

    implicitHeight: root.distinctAction ? 32 : 28
    highlightSide: parent?.isPhenixControlGroup && parent.flush && !parent.vertical
        ? ActiveIndicator.Side.Bottom : ActiveIndicator.Side.Left
    highlightAnimationMode: ActiveIndicator.AnimationMode.GrowAlong
    highlightThickness: Config.spacing.xxs

    contentItem: Item {
        implicitWidth: label.implicitWidth + Config.spacing.xs * 2
        implicitHeight: root.implicitHeight

        Text {
            id: label
            anchors.centerIn: parent
            text: root.text
            color: root.actionLabelColor
            font.pixelSize: 13
            font.bold: true
        }
    }
}
