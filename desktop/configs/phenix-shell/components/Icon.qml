import QtQuick
import QtQuick.Controls.Basic as Basic
import Quickshell
import Quickshell.Widgets
import qs.services
import "BuiltInGlyphs.js" as BuiltInGlyphs

Item {
    id: root

    property string iconName: "dialog-warning"
    property string fallbackIconName: "dialog-warning"
    // A caller can supply a state color or opt out of symbolic recoloring.
    property var color: undefined
    property bool useBuiltInGlyph: true
    property bool monochrome: source === undefined
        && (root.themeIconName || root.themeFallbackIconName).endsWith("-symbolic")
    property real implicitSize: -1
    property var source: undefined

    readonly property bool hasImplicitSize: implicitSize >= 0
    readonly property bool hasIconName: iconName !== "" || fallbackIconName !== ""

    function preferredThemeIcon(name) {
        if (source !== undefined || !useBuiltInGlyph)
            return name;
        if (!name || name.startsWith("/") || name.startsWith("file://") || name.endsWith("-symbolic"))
            return name;
        const symbolic = name + "-symbolic";
        return Quickshell.hasThemeIcon(symbolic) ? symbolic : name;
    }

    readonly property string themeIconName: preferredThemeIcon(iconName)
    readonly property string themeFallbackIconName: preferredThemeIcon(fallbackIconName)
    readonly property var iconPath: source === undefined && !builtInAsset && wifiSignalLevel < 0 && hasIconName
        ? (iconName.startsWith("/") ? Qt.resolvedUrl(iconName)
            : iconName ? Quickshell.iconPath(themeIconName, true) : "")
            || (fallbackIconName ? Quickshell.iconPath(themeFallbackIconName, true) : "")
        : undefined
    readonly property int wifiSignalLevel: useBuiltInGlyph && source === undefined
        ? BuiltInGlyphs.wifiLevel(iconName) : -1
    readonly property string builtInAsset: useBuiltInGlyph && source === undefined
        ? BuiltInGlyphs.asset(iconName) : ""
    readonly property var resolvedSource: source !== undefined ? source : builtInAsset
        ? Qt.resolvedUrl("../assets/status/" + builtInAsset + ".svg") : iconPath
    readonly property bool hasResolvedSource: wifiSignalLevel < 0 && resolvedSource !== undefined
        && resolvedSource !== null && resolvedSource !== ""
    readonly property bool tinted: root.color !== null
        && (root.color !== undefined || root.monochrome || root.builtInAsset !== "")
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

    Loader {
        anchors.centerIn: parent
        width: root.hasImplicitSize ? Math.min(root.implicitSize, root.width, root.height) : root.width
        height: root.hasImplicitSize ? Math.min(root.implicitSize, root.width, root.height) : root.height
        active: root.wifiSignalLevel >= 0
        sourceComponent: WifiSignalGlyph {
            level: root.wifiSignalLevel
            tint: root.tint
        }
    }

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
