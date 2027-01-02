import QtQuick
import QtQuick.Controls
import QtQuick.Shapes

// A page outline in its real proportions. Infinite pages are dashed.
Item {
    id:shape
    required property real pageWidth
    required property real pageHeight
    required property color ink
    property string text:""
    readonly property bool finite:pageWidth>0&&pageHeight>0
    readonly property real ratio:finite?Math.max(.5,Math.min(2,pageWidth/pageHeight)):.9
    readonly property real sheetWidth:Math.min(width,height*ratio)
    readonly property real sheetHeight:sheetWidth/ratio
    Shape {
        anchors.centerIn:parent
        width:shape.sheetWidth;height:shape.sheetHeight
        preferredRendererType:Shape.CurveRenderer
        ShapePath {
            strokeColor:shape.ink;strokeWidth:1.5
            strokeStyle:shape.finite?ShapePath.SolidLine:ShapePath.DashLine
            dashPattern:[3,3]
            fillColor:"transparent"
            PathRectangle {
                x:1;y:1;radius:3
                width:Math.max(0,shape.sheetWidth-2);height:Math.max(0,shape.sheetHeight-2)
            }
        }
    }
    Label {
        anchors.centerIn:parent
        text:shape.text
        horizontalAlignment:Text.AlignHCenter
        color:shape.ink
        font.pixelSize:12;font.weight:Font.Medium;lineHeight:.95
    }
}
