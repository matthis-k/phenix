import QtQuick

// Sibling pointer handler for EdgeDragHandle. Attach it to the host button
// rather than its contentItem so activation clicks still reach the button.
DragHandler {
    id: root

    objectName: "edgeDragHandler"
    property bool dragEnabled: true
    property bool horizontalDrag: true
    property bool verticalDrag: false
    readonly property bool dragging: active
    signal dragStarted(real dx, real dy)
    signal dragMoved(real dx, real dy)
    signal dragFinished(real dx, real dy, bool committed)

    enabled: root.dragEnabled
    target: null
    xAxis.enabled: root.horizontalDrag
    yAxis.enabled: root.verticalDrag
    cursorShape: root.horizontalDrag ? Qt.SplitHCursor : Qt.SplitVCursor
    onActiveTranslationChanged: {
        if (active)
            root.dragMoved(centroid.scenePosition.x - centroid.scenePressPosition.x,
                centroid.scenePosition.y - centroid.scenePressPosition.y);
    }
    onGrabChanged: (transition, point) => {
        const dx = point.scenePosition.x - point.scenePressPosition.x;
        const dy = point.scenePosition.y - point.scenePressPosition.y;
        if (transition === PointerDevice.GrabExclusive)
            root.dragStarted(dx, dy);
        else if (transition === PointerDevice.UngrabExclusive || transition === PointerDevice.CancelGrabExclusive)
            root.dragFinished(dx, dy, transition === PointerDevice.UngrabExclusive && point.state === EventPoint.Released);
    }
}
