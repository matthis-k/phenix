import QtQuick
import QtQuick.Controls.Basic as Controls
import QtQuick.Shapes
import Quickshell

Item {
    id: glyph

    required property string iconName
    required property color tint
    property string fallbackIconName: ""
    property int glyphSize: 20
    readonly property string themedIcon: Quickshell.iconPath(iconName, true) || (fallbackIconName ? Quickshell.iconPath(fallbackIconName, true) : "")

    implicitWidth: glyphSize
    implicitHeight: glyphSize

    Loader {
        anchors.fill: parent
        active: glyph.themedIcon !== ""
        sourceComponent: Controls.ToolButton {
            enabled: false
            focusPolicy: Qt.NoFocus
            Accessible.ignored: true
            padding: 0
            background: null
            display: Controls.AbstractButton.IconOnly
            icon.source: glyph.themedIcon
            icon.color: glyph.tint
            icon.width: glyph.glyphSize
            icon.height: glyph.glyphSize
        }
    }

    // An early/isolated Wayland session may not have an icon theme.
    Shape {
        anchors.centerIn: parent
        width: 20
        height: 20
        scale: glyph.glyphSize / width
        visible: glyph.themedIcon === ""

        ShapePath {
            fillColor: "transparent"
            strokeColor: glyph.tint
            strokeWidth: 1.65
            capStyle: ShapePath.RoundCap
            joinStyle: ShapePath.RoundJoin

            PathSvg {
                path: {
                    switch (glyph.iconName) {
                    case "system-lock-screen-symbolic":
                        return "M6 9 V6 A4 4 0 0 1 14 6 V9 M5 9 H15 Q16 9 16 10 V16 Q16 17 15 17 H5 Q4 17 4 16 V10 Q4 9 5 9 Z M10 12 V14";
                    case "system-shutdown-symbolic":
                        return "M10 2 L10 10 M6 4 A7 7 0 1 0 14 4";
                    case "system-reboot-symbolic":
                    case "view-refresh-symbolic":
                        return "M16.5 8 A7 7 0 1 0 17 12 M17 3 L17 8 L12 8";
                    case "system-suspend-hibernate-symbolic":
                        return "M15.5 15.5 A7 7 0 1 1 8 3.5 A6 6 0 0 0 15.5 15.5 Z";
                    case "system-log-out-symbolic":
                        return "M9 3 H4 V17 H9 M8 10 H17 M13 6 L17 10 L13 14";
                    case "emblem-ok-symbolic":
                        return "M4 10 L8 14 L16 6";
                    default:
                        return "M10 3 L17 16 H3 Z M10 8 L10 11 M10 13.5 L10 13.7";
                    }
                }
            }
        }
    }
}
