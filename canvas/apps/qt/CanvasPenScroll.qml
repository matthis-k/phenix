import QtQuick
import QtQuick.Controls
import QtQuick.Shapes

DragHandler {
    required property Flickable viewport
    // On Android the tablet bridge can deliver an unaccepted pen press to
    // controls as a synthesized mouse sequence. In either case, take over
    // only after movement on the scroll axis; a click still belongs to
    // its control, and another pointer handler keeps its own drag.
    property bool mouseFallback:Qt.platform.os==="android"
    objectName:viewport.objectName+"-pen-scroll"
    property bool horizontal:viewport.flickableDirection===Flickable.HorizontalFlick
    property real initialOffset:0
    target:null
    grabPermissions:PointerHandler.CanTakeOverFromItems|PointerHandler.ApprovesTakeOverByAnything
    acceptedDevices:PointerDevice.Stylus|PointerDevice.Airbrush|(mouseFallback?PointerDevice.Mouse:0)
    acceptedPointerTypes:PointerDevice.Pen|PointerDevice.Eraser|(mouseFallback?PointerDevice.Generic:0)
    xAxis.enabled:horizontal
    yAxis.enabled:!horizontal
    enabled:viewport.visible && (horizontal
        ? viewport.contentWidth>viewport.width+1 : viewport.contentHeight>viewport.height+1)
    onActiveChanged:if(active){
        viewport.cancelFlick()
        initialOffset=horizontal?viewport.contentX:viewport.contentY
    }
    onActiveTranslationChanged:if(active){
        if(horizontal)viewport.contentX=Math.max(viewport.originX,
            Math.min(viewport.originX+viewport.contentWidth-viewport.width,initialOffset-activeTranslation.x))
        else viewport.contentY=Math.max(viewport.originY,
            Math.min(viewport.originY+viewport.contentHeight-viewport.height,initialOffset-activeTranslation.y))
    }
}
