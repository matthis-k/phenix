import QtQuick
import QtQuick.Controls.Basic as Controls

Controls.TextField {
    id: control
    required property var theme
    implicitHeight: Math.max(40, theme.controlHeight + theme.unit * 4)
    padding: theme.unit * 3
    color: theme.text
    placeholderTextColor: theme.subtext1
    selectedTextColor: theme.crust
    selectionColor: theme.blue
    Accessible.name: placeholderText

    background: Rectangle {
        radius: Math.max(0, control.theme.radius - control.theme.unit)
        color: control.theme.base
        border.color: control.activeFocus ? control.theme.blue : control.theme.surface1
    }
}
