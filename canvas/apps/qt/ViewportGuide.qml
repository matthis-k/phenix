import QtQuick
import QtQuick.Shapes

// What two fingers or a trackpad are doing to the view. Everything here shows
// the zoom and angle that are applied, never the raw contacts. The scale
// belongs to the page: only the horizontal line stays with the screen.
Item {
    id: guide

    required property var surface // The CanvasItem.
    required property var theme // Role colors that suit the paper.
    required property var zoomText // Formats a scale as a percentage.

    readonly property bool zooming: surface.viewZoomGestureActive
    readonly property bool rotating: surface.viewRotationGestureActive
    // Fading out must not jump to the center of an older gesture.
    property bool followsZoom: true
    readonly property point pivot: {
        const at = followsZoom ? surface.viewZoomGestureCenter : surface.viewRotationGestureCenter;
        return Qt.point(at.x - x, at.y - y);
    }
    readonly property real activeRadius: followsZoom ? surface.viewGuideRadius : 44
    readonly property real currentZoom: surface.viewScale
    // 0 idle, 1 moving, 2 held. What was held stays so while it fades out.
    readonly property int zoomState: !zooming ? 0 : surface.viewZoomSnapLatched ? 2 : 1
    readonly property int angleState: !rotating ? 0 : surface.viewRotationSnapLatched ? 2 : 1
    property bool zoomHeld: false
    property bool angleHeld: false
    onZoomStateChanged: if (zoomState) zoomHeld = zoomState === 2
    onAngleStateChanged: if (angleState) angleHeld = angleState === 2
    readonly property real pageAngle: surface.viewRotation

    clip: true
    enabled: false // Navigation keeps ownership of its contacts.
    visible: circle.opacity > 0 || angleScale.opacity > 0

    onZoomingChanged: if (zooming) {
        followsZoom = true;
        if (!rotating)
            angleScale.drop(); // Marks of the last twist would jump here.
    }
    onRotatingChanged: if (rotating && !zooming) followsZoom = false

    function ringRadius(stop) { return activeRadius * stop / currentZoom; }
    function smoothstep(t) {
        const a = Math.max(0, Math.min(1, t));
        return a * a * (3 - 2 * a);
    }
    // A continuous logarithmic falloff, with a small notch around the active
    // circle so its own value is never drawn twice. No neighbour swaps.
    function stopOpacity(stop) {
        const distance = Math.abs(Math.log(stop / currentZoom));
        return smoothstep(distance / .065) * (1 - smoothstep(distance / .85));
    }
    // From -180 to 180, positive when the page is turned clockwise.
    function signedDegrees(radians, digits) {
        const turn = radians * 180 / Math.PI;
        const value = Number((turn - 360 * Math.ceil((turn - 180) / 360)).toFixed(digits ?? 0));
        return value === -180 ? 180 : value === 0 ? 0 : value;
    }
    function degreeText(degrees) { return String(degrees).replace("-", "−") + "°"; }
    // How far the edge of this area is from the pivot in one direction.
    function edgeDistance(angle) {
        const dx = Math.cos(angle), dy = Math.sin(angle);
        return Math.min(Math.abs(dx) < 1e-9 ? Infinity : ((dx > 0 ? width : 0) - pivot.x) / dx,
                        Math.abs(dy) < 1e-9 ? Infinity : ((dy > 0 ? height : 0) - pivot.y) / dy);
    }

    // Appears at once and fades when its movement ends.
    component Part: Item {
        id: part
        required property bool shown
        anchors.fill: parent
        opacity: 0
        visible: opacity > 0
        onShownChanged: {
            fade.stop();
            if (shown)
                opacity = 1;
            else
                fade.start();
        }
        function drop() {
            fade.stop();
            opacity = 0;
        }
        NumberAnimation { id: fade; target: part; property: "opacity"; to: 0; duration: 200 }
    }
    component Tag: Rectangle {
        property alias text: caption.text
        property bool strong: false
        property real centerX: 0
        property real centerY: 0
        width: caption.implicitWidth + 12
        height: 24
        radius: 7
        x: Math.max(3, Math.min(guide.width - width - 3, centerX - width / 2))
        y: Math.max(2, Math.min(guide.height - height - 2, centerY - height / 2))
        color: Qt.alpha(guide.theme.surface, 0.88)
        Text {
            id: caption
            anchors.centerIn: parent
            color: parent.strong ? guide.theme.accent : guide.theme.muted
            font.pixelSize: parent.strong ? 15 : 13
            font.weight: parent.strong ? Font.DemiBold : Font.Medium
        }
    }
    component Ring: Rectangle {
        property real ringRadius: 0
        property real stroke: 1
        property color ink: guide.theme.muted
        x: guide.pivot.x - width / 2
        y: guide.pivot.y - height / 2
        width: 2 * ringRadius + stroke
        height: width
        radius: width / 2
        color: "transparent"
        border.color: ink
        border.width: stroke
        // Keeps the line readable over ink.
        Rectangle {
            z: -1
            anchors.fill: parent
            anchors.margins: -1
            radius: width / 2
            color: "transparent"
            border.color: Qt.alpha(guide.theme.surface, 0.5)
            border.width: parent.stroke + 2
        }
    }
    component Stop: Item {
        id: stop
        required property int index
        required property real modelData
        readonly property real value: modelData
        readonly property real ringRadius: guide.ringRadius(value)
        readonly property real reach: Math.hypot(guide.width, guide.height)
        objectName: "viewportZoomGuide-" + value
        width: 2 * ringRadius
        height: width
        opacity: guide.stopOpacity(value) *
            guide.smoothstep((ringRadius - 16) / 14) *
            (1 - guide.smoothstep((ringRadius - reach * .8) / Math.max(1, reach * .2)))
        visible: opacity > 0
        Ring { ringRadius: stop.ringRadius; opacity: 0.7 }
        // Keep a stop's label on its own radial lane even when the zoom
        // crosses it. Fade labels near the boundary rather than piling
        // multiple clamped labels at the edge.
        Tag {
            readonly property real bearing: [-Math.PI / 2, -Math.PI / 6, -5 * Math.PI / 6][stop.index % 3]
            objectName: "viewportZoomGuideLabel-" + stop.value
            text: guide.zoomText(stop.value)
            centerX: guide.pivot.x + Math.cos(bearing) * stop.ringRadius
            centerY: guide.pivot.y + Math.sin(bearing) * stop.ringRadius
            opacity: guide.smoothstep(Math.min(centerX - width / 2, guide.width - centerX - width / 2,
                centerY - height / 2, guide.height - centerY - height / 2) / 18)
        }
    }
    // A line from the pivot to the edge, or its last part.
    component Ray: Rectangle {
        id: ray
        property real angle: 0
        property real from: 0
        property real to: 0
        property real stroke: 2
        property color ink: guide.theme.muted
        x: guide.pivot.x + from
        y: guide.pivot.y - height / 2
        width: Math.max(0, to - from)
        height: stroke + 2
        color: Qt.alpha(guide.theme.surface, 0.5)
        antialiasing: true
        transform: Rotation { origin.x: -ray.from; origin.y: ray.height / 2; angle: ray.angle * 180 / Math.PI }
        Rectangle {
            width: parent.width
            height: parent.stroke
            anchors.verticalCenter: parent.verticalCenter
            antialiasing: true
            color: parent.ink
        }
    }

    Part {
        id: angleScale
        objectName: "viewportAngleScale"
        shown: guide.rotating

        // The page's own 0 degrees.
        Shape {
            id: pageAxis
            readonly property real reach: Math.hypot(guide.width, guide.height)
            x: guide.pivot.x
            y: guide.pivot.y
            rotation: guide.pageAngle * 180 / Math.PI
            transformOrigin: Item.TopLeft
            opacity: 0.8
            ShapePath {
                strokeColor: guide.theme.muted
                strokeWidth: 1.2
                fillColor: "transparent"
                strokeStyle: ShapePath.DashLine
                dashPattern: [8, 6.7]
                startX: -pageAxis.reach
                PathLine { x: pageAxis.reach; y: 0 }
            }
        }
        Shape {
            id: turnArc
            readonly property real arcRadius: Math.min(40, guide.activeRadius / 2)
            readonly property real sweep: guide.signedDegrees(guide.pageAngle, 2)
            x: guide.pivot.x
            y: guide.pivot.y
            opacity: 0.8
            ShapePath {
                strokeColor: guide.theme.muted
                strokeWidth: 1.2
                fillColor: "transparent"
                PathAngleArc { radiusX: turnArc.arcRadius; radiusY: radiusX; startAngle: 0; sweepAngle: turnArc.sweep }
                PathAngleArc { radiusX: turnArc.arcRadius; radiusY: radiusX; startAngle: 180; sweepAngle: turnArc.sweep }
            }
        }
        Rectangle {
            objectName: "viewportHorizon"
            y: guide.pivot.y - height / 2
            width: parent.width
            height: guide.angleHeld ? 5 : 4
            color: Qt.alpha(guide.theme.surface, 0.5)
            Rectangle {
                anchors.verticalCenter: parent.verticalCenter
                width: parent.width
                height: parent.height - 2
                color: guide.theme.accent
            }
        }
        // Later labels give way to earlier ones, so the 45 degree labels go first.
        readonly property var steps: [0, 4, -2, 2, -1, 1, -3, 3]
        readonly property bool heldIsNamed: marks.some(mark => mark.held && mark.labelled)
        readonly property var marks: {
            const seen = [], result = [];
            for (const step of steps) {
                const angle = guide.pageAngle + step * Math.PI / 4;
                const edge = guide.edgeDistance(angle);
                const x = guide.pivot.x + Math.cos(angle) * (edge - 34);
                const y = guide.pivot.y + Math.sin(angle) * (edge - 34);
                const labelled = edge > 60 && seen.every(at => Math.hypot(at.x - x, at.y - y) > 46);
                if (labelled)
                    seen.push({x: x, y: y});
                result.push({angle: angle, edge: edge, x: x, y: y, labelled: labelled,
                    // The end that reads the page angle, not the opposite one.
                    held: guide.angleHeld && Math.cos(angle) > 0 && Math.abs(Math.sin(angle)) < 1e-4});
            }
            return result;
        }
        Repeater {
            model: angleScale.steps
            delegate: Item {
                id: mark
                required property int index
                required property int modelData
                readonly property var at: angleScale.marks[index]
                readonly property bool diagonal: modelData % 2 !== 0
                anchors.fill: parent
                visible: at.edge > 8
                Ray {
                    objectName: "viewportAngleMark-" + mark.modelData * 45
                    angle: mark.at.angle
                    from: mark.at.edge - (mark.at.held ? 24 : mark.diagonal ? 11 : 17)
                    to: mark.at.edge
                    stroke: mark.at.held ? 6 : mark.diagonal ? 2 : 3
                    ink: mark.at.held ? guide.theme.accent : guide.theme.muted
                }
                Tag {
                    objectName: "viewportAngleLabel-" + mark.modelData * 45
                    visible: mark.at.labelled
                    text: guide.degreeText(mark.modelData === 4 ? 180 : -mark.modelData * 45)
                    strong: mark.at.held
                    centerX: mark.at.x
                    centerY: mark.at.y
                }
            }
        }
        // A held mark already names the angle at the end of the line.
        Tag {
            objectName: "viewportAngleValue"
            visible: !angleScale.heldIsNamed
            strong: true
            text: guide.degreeText(guide.signedDegrees(guide.pageAngle))
            centerX: guide.pivot.x + Math.max(guide.activeRadius + 44,
                Math.min(guide.edgeDistance(0) - 90, guide.activeRadius + 110))
            centerY: guide.pivot.y
        }
    }
    Part {
        id: circle
        objectName: "viewportFeedback"
        shown: guide.zooming || guide.rotating

        Ring {
            objectName: "viewportZoomActiveRing"
            ringRadius: guide.activeRadius
            stroke: guide.zoomHeld ? 4 : 2
            ink: guide.theme.accent
        }
        Part {
            objectName: "viewportZoomRings"
            shown: guide.zooming && guide.surface.viewZoomGestureMoved
            Repeater {
                model: guide.surface.viewZoomGuides
                delegate: Stop {}
            }
            Tag {
                objectName: "viewportZoomValue"
                strong: true
                text: guide.zoomText(guide.currentZoom)
                centerX: guide.pivot.x
                centerY: guide.pivot.y + guide.activeRadius + 16
            }
        }
        Rectangle {
            x: guide.pivot.x - 3
            y: guide.pivot.y - 3
            width: 6
            height: 6
            radius: 3
            color: guide.theme.accent
        }
    }
}
