import QtQuick
import QtQuick.Templates as T
import "Style/Paint.js" as Paint

T.Switch {
    id: control
    ControlDesign { id: design; target: control }

    padding: design.unit
    spacing: design.unit * 2
    hoverEnabled: true
    implicitWidth: leftPadding + implicitIndicatorWidth + rightPadding + (text ? spacing + labelMetrics.advanceWidth : 0)
    implicitHeight: topPadding + Math.max(implicitIndicatorHeight, implicitContentHeight) + bottomPadding

    indicator: Rectangle {
        id: track
        implicitWidth: design.config.layout.switchTrackWidth(implicitHeight)
        implicitHeight: design.unit * 6
        x: control.text ? (control.mirrored ? control.width - control.rightPadding - width : control.leftPadding)
                        : (control.width - width) / 2
        y: (control.height - height) / 2
        radius: Math.min(design.radius, height / 2)
        color: control.checked ? design.trackInk(control.enabled, control.hovered, control.down)
            : Paint.stateColor(design.tones.control, design.tones, false, control.hovered, control.down, control.enabled, true)
        border.width: control.visualFocus ? 1 : 0
        border.color: Paint.foreground(design.tones.text, color)

        Rectangle {
            objectName: "switchThumb"
            x: design.config.layout.switchThumbCenter(track.width, track.height, control.visualPosition) - width / 2
            y: (track.height - height) / 2
            width: design.config.layout.switchThumbSize(track.height, control.checked)
            height: width
            radius: Math.max(0, track.radius - (track.height - height) / 2)
            color: Paint.foreground(design.tones.text, track.color)
        }
    }
    TextMetrics { id: labelMetrics; text: control.text; font: control.font }
    contentItem: Text {
        text: control.text
        font: control.font
        color: design.tones.text
        opacity: control.enabled ? 1 : 0.55
        verticalAlignment: Text.AlignVCenter
        leftPadding: !control.mirrored && text ? control.implicitIndicatorWidth + control.spacing : 0
        rightPadding: control.mirrored && text ? control.implicitIndicatorWidth + control.spacing : 0
        elide: Text.ElideRight
    }
}
