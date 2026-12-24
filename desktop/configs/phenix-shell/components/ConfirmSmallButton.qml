import QtQuick

import qs.services

ConfirmActionButton {
    id: root

    property string confirmText: qsTr("Confirm")

    implicitHeight: 32
    highlightSide: ActiveIndicator.Side.Left
    highlightAnimationMode: ActiveIndicator.AnimationMode.GrowAlong
    highlightThickness: Config.spacing.xxs
    readonly property color dangerTone: root.actionTones.resolveAccent("danger", Config.styling.critical)
    accentColor: root.confirming ? root.dangerTone : Config.styling.warning
    actionTint: root.confirming ? root.dangerTone : root.actionTones.text
    accessibleName: root.confirming ? root.confirmText : root.text

    contentItem: Item {
        implicitWidth: (root.distinctAction
            ? Math.max(label.implicitWidth, metrics.advanceWidth(root.text), metrics.advanceWidth(root.confirmText))
            : label.implicitWidth) + Config.spacing.xs * 2
        FontMetrics { id: metrics; font: label.font }
        implicitHeight: root.implicitHeight

        Text {
            id: label
            anchors.centerIn: parent
            text: root.confirming ? root.confirmText : root.text
            color: root.confirming
                ? (root.distinctAction ? root.actionTones.actionInk(root.dangerTone, root.stateFill) : root.dangerTone)
                : root.actionLabelColor
            font.pixelSize: 13
            font.bold: true
        }
    }
}
