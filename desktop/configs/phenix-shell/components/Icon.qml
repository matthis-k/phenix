import QtQuick
import QtQuick.Controls.Basic as Basic
import Quickshell
import Quickshell.Widgets
import qs.services

Item {
    id: root

    property string iconName: "dialog-warning"
    property string fallbackIconName: "dialog-warning"
    // A caller can supply a state color or opt out of symbolic recoloring.
    property var color: undefined
    property bool monochrome: source === undefined && iconName.endsWith("-symbolic")
    property real implicitSize: -1
    property var source: undefined

    readonly property bool hasImplicitSize: implicitSize >= 0
    readonly property bool hasIconName: iconName !== "" || fallbackIconName !== ""
    readonly property var iconPath: hasIconName
        ? (iconName ? Quickshell.iconPath(iconName, true) : "")
            || (fallbackIconName ? Quickshell.iconPath(fallbackIconName, true) : "")
        : undefined
    readonly property var resolvedSource: root.source !== undefined ? root.source : root.iconPath
    readonly property bool hasResolvedSource: root.resolvedSource !== undefined
        && root.resolvedSource !== null
        && root.resolvedSource !== ""
    readonly property bool tinted: root.color !== null
        && (root.color !== undefined || root.monochrome)
    readonly property color tint: root.color !== undefined && root.color !== null
        ? root.color
        : Config.styling.text1
    readonly property real iconScale: root.hasImplicitSize
        ? root.implicitSize / Math.max(root.width, root.height, 1)
        : 1.0

    property alias smooth: icon.smooth
    property alias mipmap: icon.mipmap

    implicitWidth: hasImplicitSize ? implicitSize : Math.max(16, parent ? parent.height : icon.implicitWidth)
    implicitHeight: hasImplicitSize ? implicitSize : Math.max(16, parent ? parent.height : icon.implicitHeight)

    IconImage {
        id: icon
        anchors.fill: parent
        visible: root.hasResolvedSource && !root.tinted
        source: visible ? root.resolvedSource : ""
        scale: root.iconScale
    }

    Loader {
        anchors.fill: parent
        active: root.hasResolvedSource && root.tinted
        // Qt's public icon API colors the image itself. The old ColorOverlay
        // shader silently left dark SVGs untinted in the software renderer.
        sourceComponent: Basic.ToolButton {
            enabled: false
            focusPolicy: Qt.NoFocus
            Accessible.ignored: true
            padding: 0
            background: null
            display: Basic.AbstractButton.IconOnly
            icon.source: root.resolvedSource
            icon.color: root.tint
            readonly property int glyphSize: Math.max(1, Math.round(root.hasImplicitSize
                ? Math.min(root.implicitSize, width, height)
                : Math.min(width, height)))
            icon.width: glyphSize
            icon.height: glyphSize
        }
    }
}
