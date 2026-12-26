import QtQuick
import QtQuick.Controls
import QtQuick.Shapes
import "FrameGlyphs.js" as Icons

ToolButton {
    id: control
    required property string symbol
    property color iconColor: palette.buttonText
    readonly property string glyphPath: Icons.path(symbol)
    property int glyphSize: 20

    property string caption: ""
    contentItem: Item {
        implicitWidth: row.implicitWidth
        implicitHeight: row.implicitHeight
        opacity: control.enabled ? 1 : 0.38
        Row {
            id: row
            anchors.centerIn: parent
            spacing: control.caption ? 4 : 0
            Shape {
                objectName: "glyph-" + control.objectName
                anchors.verticalCenter: parent.verticalCenter
                width: control.glyphSize; height: width
                preferredRendererType: Shape.CurveRenderer
                antialiasing: true
                transform: Scale { xScale: control.glyphSize / 24; yScale: xScale }
                ShapePath {
                    strokeColor: control.iconColor
                    strokeWidth: 2
                    fillColor: "transparent"
                    capStyle: ShapePath.RoundCap
                    joinStyle: ShapePath.RoundJoin
                    PathSvg { path: control.glyphPath }
                }
            }
            Label {
                anchors.verticalCenter: parent.verticalCenter
                visible: text.length>0
                text: control.caption
                color: control.iconColor
                Accessible.ignored: true
            }
        }
    }
    ToolTip.delay: 600
    ToolTip.text: Accessible.name
    ToolTip.visible: Qt.platform.os !== "android" && hovered && !down && Accessible.name.length > 0
}
