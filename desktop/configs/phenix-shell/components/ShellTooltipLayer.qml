import QtQuick
import Quickshell
import Quickshell.Wayland

PanelWindow {
    id: root

    required property Item anchorItem
    required property var panel
    required property string tooltipTitle
    required property string tooltipDetail
    required property color tooltipAccent
    required property real tooltipGap

    screen: panel?.screen ?? null
    anchors.top: true
    anchors.left: true
    margins {
        top: panel ? panel.height + tooltipGap : 0
        left: {
            if (!panel) return 0;
            const _ = [anchorItem.x, anchorItem.width, panel.windowTransform];
            const center = anchorItem.mapToItem(panel.contentItem, anchorItem.width / 2, 0).x;
            return Math.round(Math.max(tooltipGap, Math.min(center - root.implicitWidth / 2,
                panel.width - root.implicitWidth - tooltipGap)));
        }
    }

    exclusionMode: ExclusionMode.Ignore
    focusable: false
    color: "transparent"
    mask: Region {}
    implicitWidth: bubble.implicitWidth
    implicitHeight: bubble.implicitHeight
    visible: true

    WlrLayershell.layer: WlrLayer.Overlay
    WlrLayershell.namespace: "phenix-tooltip"

    ShellTooltipBubble {
        id: bubble
        anchors.fill: parent
        title: tooltipTitle
        detail: tooltipDetail
        accent: tooltipAccent
        maximumWidth: Math.min(288, Math.max(1, (panel?.width || 288) - 2 * tooltipGap))
    }
}
