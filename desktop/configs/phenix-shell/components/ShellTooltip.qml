import QtQuick
import QtQuick.Controls.Basic
import Quickshell
import qs.services
import "TooltipPlacement.js" as Placement

Item {
    id: root

    required property Item target
    property string title: ""
    required property string detail
    // Optional decoration. The owning control should expose detail to accessibility.
    property Component contentComponent
    property var accent: undefined
    property bool requested: false
    property bool abovePanel: false
    property real gap: Config.spacing.xs
    readonly property var host: target?.QsWindow.window
    readonly property bool needsLayer: abovePanel && !!host
    readonly property bool shown: requested && !!target?.visible && detail !== ""

    // Overlay tips escape clipping inside ordinary app windows. The bar is only
    // one row tall, so its native tooltip uses a click-through layer surface.
    Loader {
        id: overlayTip
        parent: root.target?.Overlay.overlay ?? null
        active: !root.needsLayer && root.shown && parent !== null
        enabled: false
        z: 100000

        readonly property var placement: {
            if (!item || !parent || !root.target) return null;
            const target = root.target;
            const width = target.width;
            const height = target.height;
            // Bind to ancestor positions as well as the anchor within viewports.
            for (let node = target; node && node !== parent; node = node.parent) {
                const _ = [node.x, node.y, node.scale, node.rotation];
            }
            const point = target.mapToItem(parent, Qt.rect(0, 0, width, height));
            return Placement.place(point, { width: Math.ceil(item.implicitWidth), height: Math.ceil(item.implicitHeight) },
                { x: 0, y: 0, width: parent.width, height: parent.height }, root.gap);
        }

        x: placement?.x ?? 0
        y: placement?.y ?? 0
        visible: placement !== null

        sourceComponent: ShellTooltipBubble {
            objectName: "shellTooltipBubble"
            paletteAnchor: root.target
            title: root.title
            detail: root.detail
            contentComponent: root.contentComponent
            preferredAccent: root.accent
            maximumWidth: Math.min(288, Math.max(1, overlayTip.parent.width - 2 * root.gap))
        }
    }

    Loader {
        active: root.needsLayer && root.shown
        Component.onCompleted: setSource(Qt.resolvedUrl("ShellTooltipLayer.qml"), {
            anchorItem: Qt.binding(() => root.target),
            panel: Qt.binding(() => root.host),
            tooltipTitle: Qt.binding(() => root.title),
            tooltipDetail: Qt.binding(() => root.detail),
            tooltipContent: Qt.binding(() => root.contentComponent),
            tooltipAccent: Qt.binding(() => root.accent),
            tooltipGap: Qt.binding(() => root.gap)
        })
    }
}
