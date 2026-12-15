import QtQuick
import QtQuick.Controls.Basic

import qs.animations as Animations
import qs.services
import "../style/Phenix/Style/Paint.js" as Paint

Switch {
    id: root

    readonly property Item paletteSurface: Paint.enclosingSurface(root)
    readonly property var tones: paletteSurface?.tones ?? Config.controlTones
    readonly property bool localPalette: tones !== Config.controlTones
    property color accentColor: localPalette ? tones.accent : Config.styling.primaryAccent
    property color knobColor: Paint.foreground(root.checked ? tones.onAccent : tones.text, track.color)
    readonly property real trackHeight: Math.min(height, availableWidth, Config.controlMetrics.switchTrackHeight)

    implicitWidth: Config.controlMetrics.switchHitWidth
    implicitHeight: Config.controlMetrics.hitHeight
    hoverEnabled: true
    spacing: 0
    padding: 0
    text: ""

    indicator: Item {
        x: root.mirrored ? root.leftPadding : root.width - root.rightPadding - width
        implicitWidth: root.implicitWidth
        implicitHeight: root.implicitHeight
        width: Math.min(implicitWidth, root.availableWidth)
        height: root.height

        Rectangle {
            id: track
            objectName: "switchTrack"
            anchors.verticalCenter: parent.verticalCenter
            // Align chrome to the end of the hit slot, even in a wider layout.
            width: Math.min(parent.width, Config.spacing.switchTrackWidth(root.trackHeight))
            x: root.mirrored ? 0 : parent.width - width
            height: root.trackHeight
            radius: Math.min(height / 2, Config.controlMetrics.outerRadius)
            color: !root.enabled ? (root.localPalette ? root.tones.control : Config.styling.bg4)
                : root.checked ? root.accentColor : root.tones.groove

            Animations.SettledStateColorBehavior on color {}
        }

        Rectangle {
            objectName: "switchFocusRing"
            anchors.fill: track
            anchors.margins: -1
            color: "transparent"
            radius: Config.controlMetrics.outerRadius > 0 ? track.radius + 1 : 0
            border.width: root.visualFocus || (root.hovered && root.enabled) ? 1 : 0
            border.color: root.visualFocus
                ? Paint.focusInk(root.accentColor, root.paletteSurface?.contentBackdrop ?? root.tones.card, root.tones.text)
                : Config.colorWithOpacity(root.accentColor, 0.48)
        }

        Rectangle {
            id: thumb
            objectName: "switchThumb"
            width: Config.spacing.switchThumbSize(track.height, root.checked)
            height: width
            property real centerX: Config.spacing.switchThumbCenter(track.width, track.height, root.visualPosition)
            x: track.x + centerX - width / 2
            y: track.y + (track.height - height) / 2
            radius: Math.max(0, track.radius - (track.height - height) / 2)
            color: root.knobColor

            Animations.SettledShiftBehavior on centerX { active: !root.pressed }
        }
    }

    contentItem: Item {
        implicitWidth: 0
        implicitHeight: 0
    }
}
