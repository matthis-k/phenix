import QtQuick
import QtQuick.Controls.Basic as Controls
import "Paint.js" as Paint

Controls.Button {
    id: control
    readonly property bool participatesInJoinedRow: true
    property bool joinsLeft: parent?.hasNeighbor?.(control, -1) ?? false
    property bool joinsRight: parent?.hasNeighbor?.(control, 1) ?? false

    property var theme: localTheme
    ControlTheme { id: localTheme; target: control }
    property bool primary: false
    property color accent: theme.blue
    implicitHeight: theme.authControlHeight ?? 44
    horizontalPadding: theme.unit * 3

    contentItem: Text {
        text: control.text
        textFormat: Text.PlainText
        color: !control.enabled ? control.theme.subtext1 : control.primary ? Paint.foreground(control.theme.crust, control.background.color) : control.theme.text
        font: control.font
        horizontalAlignment: Text.AlignHCenter
        verticalAlignment: Text.AlignVCenter
        elide: Text.ElideRight
    }

    background: JoinedSurface {
        joinsLeft: control.joinsLeft
        joinsRight: control.joinsRight
        radius: Math.max(0, control.theme.radius - control.theme.unit)
        color: !control.enabled ? control.theme.surface0
            : control.primary ? control.down ? Qt.darker(control.accent, 1.16) : control.hovered ? Qt.lighter(control.accent, 1.08) : control.accent
            : control.down || control.hovered ? control.theme.surface1 : control.theme.surface0
        border.color: {
            if (!control.visualFocus) return control.primary ? "transparent" : control.theme.surface1;
            const preferred = control.primary ? control.theme.text : control.accent;
            return Paint.focusInk(preferred, paintedBackground, control.theme.text);
        }
        border.width: control.visualFocus ? 2 : 1
    }
}
