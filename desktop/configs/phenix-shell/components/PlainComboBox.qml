import QtQuick
import QtQuick.Controls.Basic as Controls

Controls.ComboBox {
    id: control
    required property var theme
    implicitHeight: Math.max(36, theme.controlHeight + theme.unit * 3)
    leftPadding: theme.unit * 3
    rightPadding: theme.unit * 8
    palette.text: theme.text
    palette.windowText: theme.text
    palette.buttonText: theme.text
    palette.base: theme.base
    palette.highlight: theme.surface1
    palette.highlightedText: theme.text

    indicator: Text {
        x: control.width - control.theme.unit * 5
        anchors.verticalCenter: parent.verticalCenter
        text: "⌄"
        color: control.theme.subtext1
        font.pixelSize: 16
    }

    contentItem: Text {
        text: control.displayText
        textFormat: Text.PlainText
        color: control.enabled ? control.theme.text : control.theme.subtext1
        font: control.font
        verticalAlignment: Text.AlignVCenter
        elide: Text.ElideRight
    }

    background: Rectangle {
        radius: Math.max(0, control.theme.radius - control.theme.unit)
        color: control.down ? control.theme.surface0 : control.theme.base
        border.color: control.activeFocus ? control.theme.blue : control.theme.surface1
    }

    popup.background: Rectangle {
        radius: Math.max(0, control.theme.radius - control.theme.unit)
        color: control.theme.base
        border.color: control.theme.surface1
    }
}
