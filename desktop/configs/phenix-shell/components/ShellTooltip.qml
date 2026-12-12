import QtQuick
import QtQuick.Controls.Basic
import Quickshell
import qs.services

Item {
    id: root

    required property Item target
    property string title: ""
    required property string detail
    property color accent: Config.styling.text0
    property bool requested: false
    property bool abovePanel: false
    property real gap: Config.spacing.xs
    readonly property var host: target?.QsWindow.window
    readonly property bool needsLayer: abovePanel && !!host
    readonly property bool shown: requested && !!target?.visible && detail !== ""

    // Overlay tips escape clipping inside ordinary app windows. The bar is only
    // one row tall, so its native tooltip uses a click-through layer surface.
    Loader {
        parent: root.target?.Overlay.overlay ?? null
        active: !root.needsLayer && root.shown && parent !== null
        z: 100000

        sourceComponent: ShellTooltipBubble {
            objectName: "shellTooltipBubble"
            title: root.title
            detail: root.detail
            accent: root.accent
            maximumWidth: Math.min(288, Math.max(1, parent.parent.width - 2 * root.gap))

            x: {
                const container = parent.parent;
                const _ = [root.target.x, root.target.y, root.target.width, container.width];
                const center = root.target.mapToItem(container, root.target.width / 2, 0).x;
                return Math.max(root.gap, Math.min(center - width / 2, container.width - width - root.gap));
            }
            y: {
                const container = parent.parent;
                const _ = [root.target.x, root.target.y, root.target.height, container.height];
                const base = root.target.mapToItem(container, 0, 0).y;
                const below = base + root.target.height + root.gap;
                return below + height <= container.height - root.gap ? below : Math.max(root.gap, base - height - root.gap);
            }
        }
    }

    Loader {
        active: root.needsLayer && root.shown
        Component.onCompleted: setSource(Qt.resolvedUrl("ShellTooltipLayer.qml"), {
            anchorItem: Qt.binding(() => root.target),
            panel: Qt.binding(() => root.host),
            tooltipTitle: Qt.binding(() => root.title),
            tooltipDetail: Qt.binding(() => root.detail),
            tooltipAccent: Qt.binding(() => root.accent),
            tooltipGap: Qt.binding(() => root.gap)
        })
    }
}
