import QtQuick
import QtQuick.Shapes

// Three arcs and the dot are separate paths. Every state uses the same
// silhouette and no masked or overlapping full-size icons are required.
Item {
    id: root

    required property int level
    required property color tint
    readonly property color dimTint: Qt.alpha(tint, tint.a * 0.45)

    Shape {
        id: glyph
        anchors.centerIn: parent
        width: 24
        height: 24
        scale: Math.min(root.width, root.height) / width
        // Analytic curve antialiasing keeps arcs crisp at small/fractional sizes.
        preferredRendererType: Shape.CurveRenderer

        ShapePath {
            strokeWidth: 2
            strokeColor: root.level > 3 ? root.tint : root.dimTint
            fillColor: "transparent"
            capStyle: ShapePath.RoundCap
            PathSvg { path: "M2.8 8.6 A13 13 0 0 1 21.2 8.6" }
        }
        ShapePath {
            strokeWidth: 2
            strokeColor: root.level > 2 ? root.tint : root.dimTint
            fillColor: "transparent"
            capStyle: ShapePath.RoundCap
            PathSvg { path: "M5.2 11.1 A9.5 9.5 0 0 1 18.8 11.1" }
        }
        ShapePath {
            strokeWidth: 2
            strokeColor: root.level > 1 ? root.tint : root.dimTint
            fillColor: "transparent"
            capStyle: ShapePath.RoundCap
            PathSvg { path: "M7.6 13.7 A6 6 0 0 1 16.4 13.7" }
        }
        ShapePath {
            strokeWidth: -1
            fillColor: root.level > 0 ? root.tint : root.dimTint
            PathSvg { path: "M12 16.2 a1.8 1.8 0 1 0 0 3.6 a1.8 1.8 0 1 0 0 -3.6 Z" }
        }
    }
}
