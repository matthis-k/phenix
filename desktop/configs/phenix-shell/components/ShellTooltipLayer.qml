import QtQuick
import Quickshell
import Quickshell.Wayland
import "TooltipPlacement.js" as Placement

PanelWindow {
    id: root

    required property Item anchorItem
    required property var panel
    required property string tooltipTitle
    required property string tooltipDetail
    required property Component tooltipContent
    property var tooltipAccent: undefined
    required property real tooltipGap

    readonly property var placement: {
        if (!panel?.screen || !anchorItem) return null;
        const w = anchorItem.width, h = anchorItem.height;
        for (let node = anchorItem; node && node !== panel.contentItem; node = node.parent) {
            const _ = [node.x, node.y, node.scale, node.rotation];
        }
        // The native layer host is the full-width bar at the top of this screen.
        const _ = [panel.width, panel.height, panel.windowTransform];
        const point = anchorItem.mapToItem(panel.contentItem, Qt.rect(0, 0, w, h));
        return Placement.place(point, { width: implicitWidth, height: implicitHeight },
            { x: 0, y: 0, width: panel.screen.width, height: panel.screen.height }, tooltipGap);
    }

    screen: panel?.screen ?? null
    anchors.top: true
    anchors.left: true
    margins.top: placement?.y ?? 0
    margins.left: placement?.x ?? 0

    exclusionMode: ExclusionMode.Ignore
    focusable: false
    color: "transparent"
    mask: Region {}
    implicitWidth: bubble.implicitWidth
    implicitHeight: bubble.implicitHeight
    visible: placement !== null

    WlrLayershell.layer: WlrLayer.Overlay
    WlrLayershell.namespace: "phenix-tooltip"

    ShellTooltipBubble {
        id: bubble
        anchors.fill: parent
        paletteAnchor: root.anchorItem
        title: tooltipTitle
        detail: tooltipDetail
        contentComponent: tooltipContent
        preferredAccent: tooltipAccent
        maximumWidth: Math.min(288, Math.max(1, (panel?.screen?.width ?? 288) - 2 * tooltipGap))
    }
}
