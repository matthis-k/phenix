import QtQuick
import QtQuick.Shapes

// Shared edge affordance. Host owns the button's activation and disclosure
// state; this component owns the marker, pointer grab and scene-space delta.
Item {
    id: root

    property int direction: Qt.LeftArrow
    property int edgeAlignment: Qt.AlignLeft
    property color surfaceColor: "#505050"
    property color indicatorColor: "white"
    property color activeColor: indicatorColor
    property bool highlighted: false
    property bool dragEnabled: true
    property bool horizontalDrag: true
    property bool verticalDrag: false
    property string visualObjectName: "edgeDragGrip"
    readonly property int compactExtent: 12
    readonly property int markerExtent: 8
    readonly property bool verticalMarker: direction === Qt.LeftArrow || direction === Qt.RightArrow
    readonly property bool dragging: drag.active
    signal dragStarted(real dx, real dy)
    signal dragMoved(real dx, real dy)
    signal dragFinished(real dx, real dy, bool committed)

    implicitWidth: compactExtent
    implicitHeight: compactExtent

    Rectangle {
        objectName: root.visualObjectName
        width: root.verticalMarker ? root.markerExtent : Math.round(root.width * 0.62)
        height: root.verticalMarker ? Math.round(root.height * 0.62) : root.markerExtent
        x: root.verticalMarker && root.edgeAlignment === Qt.AlignLeft ? 0
            : root.verticalMarker && root.edgeAlignment === Qt.AlignRight ? root.width - width
            : Math.round((root.width - width) / 2)
        y: !root.verticalMarker && root.edgeAlignment === Qt.AlignTop ? 0
            : !root.verticalMarker && root.edgeAlignment === Qt.AlignBottom ? root.height - height
            : Math.round((root.height - height) / 2)
        radius: 2
        color: root.surfaceColor

        Shape {
            objectName: "edgeDragIndicator"
            anchors.centerIn: parent
            width: 6
            height: 10
            rotation: root.direction === Qt.RightArrow ? 180
                : root.direction === Qt.UpArrow ? 90
                : root.direction === Qt.DownArrow ? -90 : 0
            preferredRendererType: Shape.CurveRenderer
            ShapePath {
                objectName: "edgeDragIndicatorPath"
                strokeWidth: -1
                fillColor: root.highlighted || root.dragging ? root.activeColor : root.indicatorColor
                PathSvg { path: "M5 0 L1 5 L5 10 L5 7 L3 5 L5 3 Z" }
            }
        }
    }

    DragHandler {
        id: drag
        objectName: "edgeDragHandler"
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
}
