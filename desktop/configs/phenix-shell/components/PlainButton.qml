import QtQuick
import QtQuick.Controls.Basic as Controls

Controls.Button {
    id: control
    required property var theme
    property bool primary: false
    implicitHeight: Math.max(40, theme.controlHeight + theme.unit * 4)
    horizontalPadding: theme.unit * 3

    contentItem: Text {
        text: control.text
        textFormat: Text.PlainText
        color: !control.enabled ? control.theme.subtext1 : control.primary ? control.theme.crust : control.theme.text
        font: control.font
        horizontalAlignment: Text.AlignHCenter
        verticalAlignment: Text.AlignVCenter
        elide: Text.ElideRight
    }

    background: Rectangle {
        radius: Math.max(0, control.theme.radius - control.theme.unit)
        color: !control.enabled ? control.theme.surface0
            : control.primary ? control.down ? Qt.darker(control.theme.blue, 1.16) : control.theme.blue
            : control.down || control.hovered ? control.theme.surface1 : control.theme.surface0
        border.color: control.activeFocus ? control.theme.blue : control.primary ? "transparent" : control.theme.surface1
        border.width: control.activeFocus ? 2 : 1
    }
}
