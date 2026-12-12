import QtQuick
import QtQuick.Controls.Basic

import qs.animations as Animations
import qs.services

Switch {
    id: root

    property color accentColor: Config.styling.primaryAccent
    property color knobColor: Config.styling.textOnAccent
    readonly property real trackHeight: Math.min(height, Config.controlMetrics.trackHeight)

    implicitWidth: Config.controlMetrics.switchWidth
    implicitHeight: Config.controlMetrics.hitHeight
    hoverEnabled: true
    spacing: 0
    padding: 0
    text: ""

    indicator: Item {
        x: root.leftPadding
        implicitWidth: root.implicitWidth
        implicitHeight: root.implicitHeight
        width: Math.min(implicitWidth, root.availableWidth)
        height: root.height

        Rectangle {
            id: track
            objectName: "switchTrack"
            anchors.verticalCenter: parent.verticalCenter
            width: parent.width
            height: root.trackHeight
            radius: Math.min(height / 2, Config.controlMetrics.outerRadius)
            color: !root.enabled ? Config.styling.bg4 : root.checked ? root.accentColor : Config.styling.bg5

            Animations.SettledStateColorBehavior on color {}
        }

        Rectangle {
            anchors.fill: track
            anchors.margins: -1
            color: "transparent"
            radius: Config.controlMetrics.outerRadius > 0 ? track.radius + 1 : 0
            border.width: root.visualFocus || (root.hovered && root.enabled) ? 1 : 0
            border.color: root.visualFocus ? Config.styling.primaryAccent
                : Config.colorWithOpacity(root.accentColor, 0.48)
        }

        Rectangle {
            id: thumb
            objectName: "switchThumb"
            readonly property real inset: Math.min(Config.controlMetrics.thumbInset, track.height / 4)
            readonly property real travel: Math.max(0, track.width - width - inset * 2)
            width: Math.max(0, Math.min(track.width, track.height) - inset * 2)
            height: width
            x: inset + root.visualPosition * travel
            anchors.verticalCenter: track.verticalCenter
            radius: Math.min(height / 2, Config.controlMetrics.outerRadius * 0.67)
            color: root.knobColor

            Animations.SettledShiftBehavior on x { active: !root.pressed }
        }
    }

    contentItem: Item {
        implicitWidth: 0
        implicitHeight: 0
    }
}
