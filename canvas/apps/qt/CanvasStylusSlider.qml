import QtQuick
import QtQuick.Controls
import QtQuick.Shapes

Slider {
    id:control
    readonly property bool verticalPen:orientation===Qt.Vertical
    property real penInset:verticalPen?topPadding+(handle?handle.height/2:0)
        :leftPadding+(handle?handle.width/2:0)
    signal penMoved(real fraction)
    signal penFinished()
    function samplePen(p) {
        const extent=verticalPen?height:width
        const where=verticalPen?p.y:p.x
        const fraction=Math.max(0,Math.min(1,(where-penInset)/Math.max(1,extent-2*penInset)))
        penMoved(verticalPen||mirrored?1-fraction:fraction)
    }
    DragHandler {
        target:null
        // A vertical quick slider and its viewport share an axis. Give
        // the slider's child handler first refusal for Android pen input
        // even when Qt presents that input as a mouse drag.
        readonly property bool mouseFallback:control.verticalPen&&Qt.platform.os==="android"
        acceptedDevices:PointerDevice.Stylus|PointerDevice.Airbrush|(mouseFallback?PointerDevice.Mouse:0)
        acceptedPointerTypes:PointerDevice.Pen|PointerDevice.Eraser|(mouseFallback?PointerDevice.Generic:0)
        xAxis.enabled:!control.verticalPen
        yAxis.enabled:control.verticalPen
        onActiveChanged:if(!active)control.penFinished()
        onCentroidChanged:if(active)control.samplePen(centroid.position)
    }
    TapHandler {
        acceptedDevices:PointerDevice.Stylus|PointerDevice.Airbrush
        acceptedPointerTypes:PointerDevice.Pen|PointerDevice.Eraser
        onTapped:point=>{control.samplePen(point.position);control.penFinished()}
    }
}
