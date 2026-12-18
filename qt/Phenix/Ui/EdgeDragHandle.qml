import QtQuick
import QtQuick.Shapes

// Shared expandable-edge indicator. Hosts own activation, focus and a
// sibling EdgeDragHandler so the host button keeps pointer clicks.
Item {
    id: root

    property int direction: Qt.LeftArrow
    property int edgeAlignment: Qt.AlignLeft
    property color surfaceColor: "#505050"
    property color indicatorColor: "white"
    property color activeColor: indicatorColor
    property bool highlighted: false
    property bool dragging: false
    property string visualObjectName: "edgeDragGrip"
    property string indicatorObjectName: "edgeDragIndicator"
    readonly property int compactExtent: 12
    readonly property int markerExtent: 8
    readonly property bool verticalMarker: direction === Qt.LeftArrow || direction === Qt.RightArrow
    // Set cue to "both", "left", "right" or "none" for the expandable sidebar
    // pill. An empty cue keeps the slim handle used by the desktop Shell.
    property string cue: ""
    readonly property bool pillMarker: cue.length > 0
    property real markerWidth: verticalMarker ? markerExtent : Math.round(root.width * 0.62)
    property real markerHeight: verticalMarker ? Math.round(root.height * 0.62) : markerExtent
    property real markerRadius: 2
    property real markerOffset: 0

    implicitWidth: compactExtent
    implicitHeight: compactExtent

    Rectangle {
        objectName: root.visualObjectName
        width: root.markerWidth
        height: root.markerHeight
        radius: root.pillMarker ? root.markerRadius : 2
        x: root.pillMarker
            ? Math.round((root.width - width) / 2 + root.markerOffset)
            : root.verticalMarker && root.edgeAlignment === Qt.AlignLeft ? 0
            : root.verticalMarker && root.edgeAlignment === Qt.AlignRight ? root.width - width
            : Math.round((root.width - width) / 2)
        y: root.pillMarker
            ? Math.round((root.height - height) / 2)
            : !root.verticalMarker && root.edgeAlignment === Qt.AlignTop ? 0
            : !root.verticalMarker && root.edgeAlignment === Qt.AlignBottom ? root.height - height
            : Math.round((root.height - height) / 2)
        color: root.surfaceColor

        Shape {
            objectName: root.pillMarker ? "" : root.indicatorObjectName
            visible: !root.pillMarker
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

        Canvas {
            id: pillIndicator
            objectName: root.pillMarker ? root.indicatorObjectName : ""
            visible: root.pillMarker && root.cue !== "none"
            anchors.centerIn: parent
            width: 8
            height: 12
            onPaint: {
                const p = getContext("2d");
                p.reset();
                const c = root.surfaceColor;
                const l = .2126 * c.r + .7152 * c.g + .0722 * c.b;
                p.fillStyle = l > .55 ? "#111827" : "#ffffff";
                p.beginPath();
                if (root.cue === "both") {
                    p.moveTo(0, 6);
                    p.lineTo(4, 2);
                    p.lineTo(8, 6);
                    p.lineTo(4, 10);
                } else {
                    const right = root.cue === "right";
                    const x = v => right ? v : 8 - v;
                    for (const [i, point] of [[1, 1], [7, 6], [1, 11], [1, 8], [4, 6], [1, 4]].entries()) {
                        if (i === 0)
                            p.moveTo(x(point[0]), point[1]);
                        else
                            p.lineTo(x(point[0]), point[1]);
                    }
                }
                p.closePath();
                p.fill();
            }
            Connections {
                target: root
                function onCueChanged() { pillIndicator.requestPaint(); }
                function onSurfaceColorChanged() { pillIndicator.requestPaint(); }
                function onPillMarkerChanged() { pillIndicator.requestPaint(); }
            }
        }
    }
}
