import QtQuick
import QtQuick.Templates as T

T.Slider {
    id: control
    ControlDesign { id: design; target: control }
    readonly property real trackThickness: Math.max(design.unit * 2, design.config.controlHeight - design.unit * 2)
    readonly property real markerThickness: design.unit
    readonly property real markerTravel: Math.max(0, (horizontal ? availableWidth : availableHeight) - markerThickness)

    implicitWidth: horizontal ? design.unit * 36 + leftPadding + rightPadding : design.config.controlHeight
    implicitHeight: vertical ? design.unit * 36 + topPadding + bottomPadding : design.config.controlHeight
    padding: design.unit
    hoverEnabled: true

    background: Rectangle {
        id: track
        x: control.horizontal ? control.leftPadding : (control.width - width) / 2
        y: control.horizontal ? (control.height - height) / 2 : control.topPadding
        width: control.horizontal ? control.availableWidth : control.trackThickness
        height: control.horizontal ? control.trackThickness : control.availableHeight
        radius: Math.min(design.radiusHint >= 0 ? design.radius : design.radius / 3, width / 2, height / 2)
        color: design.tones.control
        Item {
            id: filledRegion
            readonly property bool reverse: control.vertical || control.mirrored
            width: control.horizontal ? Math.min(track.width, control.position * control.markerTravel + control.markerThickness / 2) : track.width
            height: control.horizontal ? track.height : Math.min(track.height, control.position * control.markerTravel + control.markerThickness / 2)
            x: control.horizontal && reverse ? track.width - width : 0
            y: control.vertical ? track.height - height : 0
            visible: control.position > 0
            clip: true
            Rectangle {
                x: -filledRegion.x
                y: -filledRegion.y
                width: track.width
                height: track.height
                radius: track.radius
                color: design.trackInk(control.enabled, control.hovered, control.pressed)
            }
        }
    }

    handle: Rectangle {
        x: control.horizontal ? control.leftPadding + control.visualPosition * control.markerTravel : (control.width - width) / 2
        y: control.horizontal ? (control.height - height) / 2 : control.topPadding + control.visualPosition * control.markerTravel
        width: control.horizontal ? control.markerThickness : control.trackThickness
        height: control.horizontal ? control.trackThickness : control.markerThickness
        radius: Math.min(design.radius, control.markerThickness / 2)
        color: design.tones.text
        border.width: control.visualFocus ? 1 : 0
        border.color: design.tones.card
        opacity: control.enabled ? 1 : 0.55
    }
}
