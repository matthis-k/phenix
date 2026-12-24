import QtQuick
import QtQuick.Layouts
import "Geometry.js" as Geometry

GridLayout {
    id: root

    property bool vertical: false
    property string joinMode: "auto"
    property real spacingUnit: Metrics.spacingUnit
    property real preferredGap: spacingUnit / 2
    property Item cornerOf: null
    property real cornerInset: cornerOf?.contentInset ?? 0

    // Adapter for consumers that already draw their own button backgrounds.
    property real outerRadius: -1
    readonly property real childRadius: outerRadius < 0 ? -1
        : Geometry.insetRadius(outerRadius, cornerInset)

    readonly property bool isPhenixControlGroup: true
    readonly property bool flush: joinMode === "joined"
        || (joinMode === "auto" && preferredGap < spacingUnit)

    columns: vertical ? 1 : -1
    rows: vertical ? -1 : 1
    flow: vertical ? GridLayout.TopToBottom : GridLayout.LeftToRight
    rowSpacing: flush ? 0 : Math.max(0, preferredGap)
    columnSpacing: rowSpacing

    function hasNeighbor(control, direction) {
        const mirrored = (layoutDirection === Qt.RightToLeft) !== LayoutMirroring.enabled;
        return !vertical && neighbor(control, mirrored ? -direction : direction);
    }

    function hasVerticalNeighbor(control, direction) {
        return vertical && neighbor(control, direction);
    }

    function neighbor(control, step) {
        if (!flush)
            return false;
        const items = Array.from(children);
        const start = items.indexOf(control);
        if (start < 0)
            return false;
        for (let i = start + step; i >= 0 && i < items.length; i += step) {
            const item = items[i];
            if (item.visible && !(item instanceof Repeater))
                return item.isPhenixSurface === true
                    || item.background?.isPhenixSurface === true
                    || item.participatesInJoinedRow === true;
        }
        return false;
    }
}
