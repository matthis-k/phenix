import QtQuick

Item {
    required property var frame
    objectName: "example-" + frame.context + "-" + frame.id
    property int localCounter: 0
    function interceptsCanvasInput(point) {
        return contains(mapFromItem(null,point.x,point.y))
    }
}
