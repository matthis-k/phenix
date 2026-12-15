import QtQuick
import QtQuick.Controls.Basic as Controls
import "Paint.js" as Paint

Controls.TextField {
    id: control
    property var theme: localTheme
    ControlTheme { id: localTheme; target: control }
    implicitHeight: theme.authControlHeight ?? Math.max(40, theme.controlHeight + theme.unit * 4)
    padding: theme.unit * 3
    color: theme.text
    placeholderTextColor: theme.subtext1
    selectedTextColor: theme.crust
    selectionColor: theme.blue
    Accessible.name: placeholderText

    background: Rectangle {
        radius: Math.max(0, control.theme.radius - control.theme.unit)
        color: control.theme.base
        border.width: control.activeFocus ? 2 : 1
        border.color: {
            if (control.activeFocus) return Paint.focusInk(control.theme.blue, color, control.theme.text);
            const surface = localTheme.parentSurface;
            return control.theme === localTheme && surface
                ? localTheme.tones.actionOutline(surface.contentBackdrop, localTheme.tones.text)
                : control.theme.surface1;
        }
    }
}
